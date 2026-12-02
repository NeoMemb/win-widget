use std::cell::Cell;
use std::ptr::null;
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::appearance::Palette;
use crate::clock::{self, WIDGET_COUNT, draw_display};
use crate::icons::{draw_widget_icon, rounded_surface};

#[derive(Clone, Copy)]
struct Drag {
    index: usize,
    cursor: POINT,
    bounds: RECT,
}

thread_local! {
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
}

struct Projection {
    canvas: RECT,
    desktop: POINT,
    factor: f64,
}

impl Projection {
    fn new(canvas: RECT) -> Self {
        unsafe {
            let width = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let height = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
            let scale = (f64::from(canvas.right - canvas.left - 12) / f64::from(width))
                .min(f64::from(canvas.bottom - canvas.top - 12) / f64::from(height))
                .max(0.001);
            let w = (f64::from(width) * scale).round() as i32;
            let h = (f64::from(height) * scale).round() as i32;
            let x = (canvas.left + canvas.right - w) / 2;
            let y = (canvas.top + canvas.bottom - h) / 2;
            Self {
                canvas: RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                desktop: POINT {
                    x: GetSystemMetrics(SM_XVIRTUALSCREEN),
                    y: GetSystemMetrics(SM_YVIRTUALSCREEN),
                },
                factor: scale,
            }
        }
    }

    fn project(&self, rect: RECT) -> RECT {
        let x =
            |pos| self.canvas.left + (f64::from(pos - self.desktop.x) * self.factor).round() as i32;
        let y =
            |pos| self.canvas.top + (f64::from(pos - self.desktop.y) * self.factor).round() as i32;
        RECT {
            left: x(rect.left),
            top: y(rect.top),
            right: x(rect.right),
            bottom: y(rect.bottom),
        }
    }

    fn unproject(&self, x: i32, y: i32) -> POINT {
        POINT {
            x: self.desktop.x + (f64::from(x - self.canvas.left) / self.factor).round() as i32,
            y: self.desktop.y + (f64::from(y - self.canvas.top) / self.factor).round() as i32,
        }
    }
}

fn cursor(window: HWND) -> Option<POINT> {
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) != 0 && ScreenToClient(window, &mut point) != 0 })
        .then_some(point)
}

fn contains(rect: RECT, point: POINT) -> bool {
    (rect.left..rect.right).contains(&point.x) && (rect.top..rect.bottom).contains(&point.y)
}

pub fn begin(window: HWND, canvas: RECT) {
    if clock::layout_locked() {
        return;
    }
    let Some(point) = cursor(window) else { return };
    let projection = Projection::new(canvas);
    if !contains(projection.canvas, point) {
        return;
    }

    for index in 0..WIDGET_COUNT {
        if clock::visibility() & (1 << index) == 0 {
            continue;
        }
        let Some(bounds) = clock::widget_bounds(index).map(|bounds| projection.project(bounds))
        else {
            continue;
        };
        if contains(bounds, point) {
            unsafe { SetCapture(window) };
            if unsafe { GetCapture() } == window {
                DRAG.set(Some(Drag {
                    index,
                    cursor: point,
                    bounds,
                }));
                refresh(window);
            }
            break;
        }
    }
}

pub fn moving() -> bool {
    DRAG.get().is_some()
}

pub fn cancel(window: HWND) {
    if DRAG.take().is_some() {
        if unsafe { GetCapture() } == window {
            unsafe { ReleaseCapture() };
        }
        refresh(window);
    }
}

pub fn finish(window: HWND, canvas: RECT) {
    if let Some(drag) = DRAG.take() {
        let projection = Projection::new(canvas);
        if let Some(point) = cursor(window) {
            let bounds = moved(drag, point, projection.canvas);
            if bounds.left != drag.bounds.left || bounds.top != drag.bounds.top {
                clock::set_widget_position(
                    drag.index,
                    projection.unproject(bounds.left, bounds.top),
                );
            }
        }
        unsafe { ReleaseCapture() };
        refresh(window);
    }
}

fn moved(drag: Drag, point: POINT, canvas: RECT) -> RECT {
    let width = drag.bounds.right - drag.bounds.left;
    let height = drag.bounds.bottom - drag.bounds.top;
    let x = (drag.bounds.left + point.x - drag.cursor.x)
        .clamp(canvas.left, (canvas.right - width).max(canvas.left));
    let y = (drag.bounds.top + point.y - drag.cursor.y)
        .clamp(canvas.top, (canvas.bottom - height).max(canvas.top));
    RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

pub fn refresh(window: HWND) {
    unsafe { InvalidateRect(window, null(), 0) };
}

pub fn paint(window: HWND, dc: HDC, canvas: RECT, palette: &Palette) {
    let projection = Projection::new(canvas);
    rounded_surface(dc, canvas, 20, palette.sidebar, palette.edge);
    rounded_surface(dc, projection.canvas, 8, palette.background, palette.edge);
    let state = unsafe { SaveDC(dc) };
    if state == 0 {
        return;
    }
    unsafe {
        let inner = projection.canvas;
        IntersectClipRect(dc, inner.left, inner.top, inner.right, inner.bottom);
    }
    let active = DRAG.get();
    let point = cursor(window);
    let now = DateTime::<Utc>::from(SystemTime::now());
    // The host stacks the lower indices on top. Draw them last in the preview.
    for index in (0..WIDGET_COUNT).rev() {
        if clock::visibility() & (1 << index) == 0 {
            continue;
        }
        let Some(bounds) = clock::widget_bounds(index) else {
            continue;
        };
        let bounds = if let (Some(drag), Some(point)) = (active, point)
            && drag.index == index
        {
            moved(drag, point, projection.canvas)
        } else {
            projection.project(bounds)
        };
        if bounds.right <= bounds.left || bounds.bottom <= bounds.top {
            continue;
        }
        let clip = unsafe { SaveDC(dc) };
        if clip == 0 {
            continue;
        }
        unsafe { IntersectClipRect(dc, bounds.left, bounds.top, bounds.right, bounds.bottom) };
        rounded_surface(dc, bounds, 10, palette.surface, palette.accent[index]);
        let icon = (bounds.bottom - bounds.top).clamp(10, 17);
        draw_widget_icon(
            dc,
            index,
            bounds.left + 4,
            bounds.top + 3,
            icon,
            palette.accent[index],
        );
        if bounds.right - bounds.left >= 46 && bounds.bottom - bounds.top >= 31 {
            let label = if index < 2 {
                crate::world_clock::display(index, now).1
            } else {
                clock::widget_name(index)
            };
            draw_display(
                dc,
                bounds.left + 5,
                bounds.top + icon + 6,
                12,
                palette.text,
                &label,
            );
        }
        unsafe { RestoreDC(dc, clip) };
    }
    unsafe { RestoreDC(dc, state) };
}
