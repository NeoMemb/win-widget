//! Loads the desktop wallpaper and draws the liquid glass patch behind each tile.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime};

use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform,
    ColorManagementMode, ExifOrientationMode,
};
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::UI::Shell::{
    DESKTOP_WALLPAPER_POSITION, DWPOS_CENTER, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE,
    DesktopWallpaper, IDesktopWallpaper,
};
use windows::core::{PCWSTR, PWSTR, Result};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;

use crate::{appearance, glass};

/// What Windows reports for one monitor. A change here triggers a reload.
#[derive(Clone, PartialEq)]
struct Source {
    area: [i32; 4], // left, top, right, bottom in physical pixels
    path: String,
    modified: Option<SystemTime>,
    position: i32,
    color: u32, // 0x00RRGGBB
}

struct Screen {
    area: [i32; 4],
    pixels: Vec<u32>,
}

type Key = (i32, i32, i32, i32, u64, bool);

thread_local! {
    static RECEIVER: RefCell<Option<Receiver<Vec<Screen>>>> = const { RefCell::new(None) };
    static SCREENS: RefCell<Vec<Screen>> = const { RefCell::new(Vec::new()) };
    static CACHE: RefCell<HashMap<usize, (Key, Vec<u32>)>> = RefCell::new(HashMap::new());
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

/// Starts the worker that watches the wallpaper.
pub fn start() {
    let (sender, receiver) = mpsc::channel();
    RECEIVER.set(Some(receiver));
    std::thread::spawn(move || watch(sender));
}

/// Returns true when a new wallpaper has arrived.
pub fn poll() -> bool {
    let latest = RECEIVER.with_borrow(|receiver| receiver.as_ref()?.try_iter().last());
    let Some(screens) = latest else {
        return false;
    };
    SCREENS.set(screens);
    GENERATION.set(GENERATION.get() + 1);
    true
}

pub fn ready() -> bool {
    SCREENS.with_borrow(|screens| !screens.is_empty())
}

fn watch(sender: Sender<Vec<Screen>>) {
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        return;
    }
    let mut previous = Vec::new();
    loop {
        // On failure keep the last good image and try again later.
        if let Ok(sources) = sources()
            && sources != previous
            && let Ok(screens) = compose(&sources)
        {
            if sender.send(screens).is_err() {
                return;
            }
            previous = sources;
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

fn take_string(value: PWSTR) -> String {
    let text = unsafe { value.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(value.0 as *const _)) };
    text
}

fn sources() -> Result<Vec<Source>> {
    unsafe {
        let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        let position = desktop.GetPosition()?.0;
        let color = desktop.GetBackgroundColor()?.0;
        let color = (color & 0xff) << 16 | (color & 0xff00) | (color >> 16) & 0xff;
        let mut sources = Vec::new();
        for index in 0..desktop.GetMonitorDevicePathCount()? {
            let id = take_string(desktop.GetMonitorDevicePathAt(index)?);
            let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
            // Detached monitors are still listed but have no rectangle.
            let Ok(area) = desktop.GetMonitorRECT(PCWSTR(wide.as_ptr())) else {
                continue;
            };
            let path = desktop
                .GetWallpaper(PCWSTR(wide.as_ptr()))
                .map(take_string)
                .unwrap_or_default();
            sources.push(Source {
                area: [area.left, area.top, area.right, area.bottom],
                modified: std::fs::metadata(&path).and_then(|m| m.modified()).ok(),
                path,
                position,
                color,
            });
        }
        Ok(sources)
    }
}

fn compose(sources: &[Source]) -> Result<Vec<Screen>> {
    // Bounds of all monitors, used by the "Span" mode.
    let mut all = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    for s in sources {
        all = [
            all[0].min(s.area[0]),
            all[1].min(s.area[1]),
            all[2].max(s.area[2]),
            all[3].max(s.area[3]),
        ];
    }
    sources.iter().map(|source| screen(source, all)).collect()
}

fn screen(source: &Source, all: [i32; 4]) -> Result<Screen> {
    let area = source.area;
    let (width, height) = ((area[2] - area[0]).max(1), (area[3] - area[1]).max(1));
    let mut pixels = vec![source.color; width as usize * height as usize];
    if source.path.is_empty() {
        return Ok(Screen { area, pixels });
    }

    let bytes = std::fs::read(&source.path).map_err(|_| windows::core::Error::from_thread())?;
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(&bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (iw, ih) = (decoder.PixelWidth()? as f64, decoder.PixelHeight()? as f64);

    let position = DESKTOP_WALLPAPER_POSITION(source.position);
    let span = position == DWPOS_SPAN;
    let (cw, ch) = if span {
        ((all[2] - all[0]) as f64, (all[3] - all[1]) as f64)
    } else {
        (width as f64, height as f64)
    };
    let (sw, sh) = if position == DWPOS_STRETCH {
        (cw, ch)
    } else if position == DWPOS_CENTER || position == DWPOS_TILE {
        (iw, ih)
    } else {
        let (x, y) = (cw / iw, ch / ih);
        let scale = if position == DWPOS_FIT {
            x.min(y)
        } else {
            x.max(y)
        }; // Fit, else Fill/Span
        (iw * scale, ih * scale)
    };
    let (sw, sh) = (sw.round().max(1.0) as i32, sh.round().max(1.0) as i32);

    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(sw as u32)?;
    transform.SetScaledHeight(sh as u32)?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let image = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    let image = image.as_slice();

    // Where the scaled image's top-left corner sits, relative to this monitor.
    let (ox, oy) = if position == DWPOS_TILE {
        (0, 0)
    } else if span {
        (
            all[0] - area[0] + (all[2] - all[0] - sw) / 2,
            all[1] - area[1] + (all[3] - all[1] - sh) / 2,
        )
    } else {
        ((width - sw) / 2, (height - sh) / 2)
    };
    for y in 0..height {
        for x in 0..width {
            let (mut ix, mut iy) = (x - ox, y - oy);
            if position == DWPOS_TILE {
                (ix, iy) = (ix.rem_euclid(sw), iy.rem_euclid(sh));
            }
            if (0..sw).contains(&ix) && (0..sh).contains(&iy) {
                let at = (iy as usize * sw as usize + ix as usize) * 4;
                if let Some(&[b, g, r, _]) = image.get(at..at + 4) {
                    pixels[(y * width + x) as usize] = u32::from_le_bytes([b, g, r, 0]);
                }
            }
        }
    }
    Ok(Screen { area, pixels })
}

/// Copies the wallpaper behind `bounds` (screen coordinates), plus `pad` pixels around it.
fn crop(bounds: &RECT, w: usize, h: usize, pad: usize) -> Option<Vec<u32>> {
    SCREENS.with_borrow(|screens| {
        let (cx, cy) = (
            (bounds.left + bounds.right) / 2,
            (bounds.top + bounds.bottom) / 2,
        );
        let screen = screens
            .iter()
            .find(|s| (s.area[0]..s.area[2]).contains(&cx) && (s.area[1]..s.area[3]).contains(&cy))
            .or_else(|| screens.first())?;
        let [left, top, right, bottom] = screen.area;
        let width = (right - left).max(1);
        let (w, h, pad) = (w + 2 * pad, h + 2 * pad, pad as i32);
        Some(
            (0..w * h)
                .map(|i| {
                    let x = (bounds.left - left - pad + (i % w) as i32).clamp(0, width - 1);
                    let y = (bounds.top - top - pad + (i / w) as i32)
                        .clamp(0, (bottom - top - 1).max(0));
                    screen.pixels[(y * width + x) as usize]
                })
                .collect(),
        )
    })
}

fn render(bounds: &RECT, w: usize, h: usize, dpi: u32) -> Option<Vec<u32>> {
    let look = appearance::current();
    let scale = dpi as f32 / 96.0;
    let pad = (96.0 * scale).round() as usize;
    let background = crop(bounds, w, h, pad)?;
    let base = glass::Glass::default();
    let mut pixels = glass::render(
        &background,
        w,
        h,
        pad,
        glass::Glass {
            radius: base.radius * scale,
            z_radius: base.z_radius * scale,
            blur_px: (base.blur_px as f32 * scale).round() as usize,
            ..base
        },
    );
    // Mix in the theme's surface colour so text stays readable on any wallpaper.
    let surface = look.palette().surface; // COLORREF: 0x00BBGGRR
    let tint = [
        surface & 0xff,
        (surface >> 8) & 0xff,
        (surface >> 16) & 0xff,
    ];
    let amount = if look.light { 45 } else { 8 }; // percent
    for pixel in &mut pixels {
        let mut out = 0;
        for (n, shift) in [16, 8, 0].into_iter().enumerate() {
            let value = (*pixel >> shift) & 0xff;
            out |= ((value * (100 - amount) + tint[n] * amount) / 100) << shift;
        }
        *pixel = out;
    }
    Some(pixels)
}

/// Draws the glass background. Returns false if no wallpaper is available yet.
pub fn paint(window: HWND, dc: HDC, rect: RECT, dragging: bool) -> bool {
    let (w, h) = (rect.right.max(0) as usize, rect.bottom.max(0) as usize);
    let mut bounds = RECT::default();
    if w == 0 || h == 0 || unsafe { GetWindowRect(window, &mut bounds) } == 0 {
        return false;
    }
    let key = (
        bounds.left,
        bounds.top,
        rect.right,
        rect.bottom,
        GENERATION.get(),
        appearance::current().light,
    );
    CACHE.with_borrow_mut(|cache| {
        let id = window as usize;
        // While dragging, reuse the old image to keep movement smooth.
        let fresh = cache
            .get(&id)
            .is_some_and(|(old, pixels)| *old == key || (dragging && pixels.len() == w * h));
        if !fresh {
            let dpi = unsafe { GetDpiForWindow(window) }.max(96);
            let Some(pixels) = render(&bounds, w, h, dpi) else {
                return false;
            };
            cache.insert(id, (key, pixels));
        }
        let pixels = &cache[&id].1;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: rect.right,
                biHeight: -rect.bottom, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            SetDIBitsToDevice(
                dc,
                0,
                0,
                w as u32,
                h as u32,
                0,
                0,
                0,
                h as u32,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            ) != 0
        }
    })
}
