//! Loads the desktop wallpaper and icons, and draws the liquid glass patch behind each tile.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::{null, null_mut};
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
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetShellWindow, GetWindowRect, HWND_NOTOPMOST, HWND_TOPMOST, IsHungAppWindow,
    KillTimer, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetTimer, SetWindowDisplayAffinity,
    SetWindowPos, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
};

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

#[derive(Clone, PartialEq)]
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
    static LIVE: Cell<usize> = const { Cell::new(0) }; // window being dragged
}

/// Timer that redraws the dragged tile.
pub const LIVE_TIMER: usize = 0x6c67;

/// Lifts a tile above all windows and redraws it from the live screen. Does
/// nothing if Windows cannot hide the tile from capture, because the glass would
/// then refract itself.
pub fn start_live(window: HWND) {
    unsafe {
        if SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE) == 0 {
            return;
        }
        LIVE.set(window as usize);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, flags);
        DwmFlush(); // let the exclusion take effect before the first capture
        SetTimer(window, LIVE_TIMER, 33, None);
        InvalidateRect(window, null(), 0);
    }
}

/// Ends live mode. The caller then restores the desktop z-order.
pub fn end_live(window: HWND) {
    if LIVE.get() != window as usize {
        return;
    }
    LIVE.set(0);
    CACHE.with_borrow_mut(|cache| cache.remove(&(window as usize)));
    unsafe {
        KillTimer(window, LIVE_TIMER);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
        SetWindowDisplayAffinity(window, WDA_NONE);
        InvalidateRect(window, null(), 0);
    }
}

/// Copies the screen around `bounds` into a buffer shrunk by `shrink`.
fn capture(bounds: &RECT, pad: usize, shrink: usize, bw: usize, bh: usize) -> Option<Vec<u32>> {
    let info = bitmap_info(bw as i32, bh as i32);
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut pixels = None;
        if !screen.is_null() && !dc.is_null() && !bitmap.is_null() {
            let old = SelectObject(dc, bitmap);
            SetStretchBltMode(dc, HALFTONE);
            let pad = (pad * shrink) as i32;
            if StretchBlt(
                dc,
                0,
                0,
                bw as i32,
                bh as i32,
                screen,
                bounds.left - pad,
                bounds.top - pad,
                (bw * shrink) as i32,
                (bh * shrink) as i32,
                SRCCOPY,
            ) != 0
            {
                GdiFlush();
                let data = std::slice::from_raw_parts(bits.cast::<u32>(), bw * bh);
                pixels = Some(data.iter().map(|p| p & 0x00ff_ffff).collect());
            }
            SelectObject(dc, old);
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !dc.is_null() {
            DeleteDC(dc);
        }
        if !screen.is_null() {
            ReleaseDC(null_mut(), screen);
        }
        pixels
    }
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
    let mut wallpaper = Vec::new();
    let mut sent = Vec::new();
    loop {
        // On failure keep the last good image and try again later.
        if let Ok(sources) = sources()
            && sources != previous
            && let Ok(screens) = compose(&sources)
        {
            wallpaper = screens;
            previous = sources;
        }
        if !wallpaper.is_empty() {
            let mut scene = wallpaper.clone();
            add_desktop_icons(&mut scene);
            // Redraw the tiles only when something visibly changed.
            if scene != sent {
                sent = scene.clone();
                if sender.send(scene).is_err() {
                    return;
                }
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The top-level window that holds the desktop icons: Progman, or a WorkerW.
fn icon_host() -> Option<HWND> {
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let view = wide("SHELLDLL_DefView");
    let worker = wide("WorkerW");
    let has_view = |window: HWND| unsafe {
        !FindWindowExW(window, null_mut(), view.as_ptr(), null()).is_null()
    };
    let shell = unsafe { GetShellWindow() };
    if !shell.is_null() && has_view(shell) {
        return Some(shell);
    }
    let mut window = null_mut();
    loop {
        window = unsafe { FindWindowExW(null_mut(), window, worker.as_ptr(), null()) };
        if window.is_null() {
            return None;
        }
        if has_view(window) {
            return Some(window);
        }
    }
}

/// Renders the desktop window, including its icons, and lays it over the
/// wallpaper. Other apps and our own tiles are separate windows, so are excluded.
fn add_desktop_icons(screens: &mut [Screen]) {
    const RENDER_FULL_CONTENT: u32 = 2;
    let Some(host) = icon_host() else {
        return;
    };
    let mut bounds = RECT::default();
    if unsafe { IsHungAppWindow(host) != 0 || GetWindowRect(host, &mut bounds) == 0 } {
        return;
    }
    let (w, h) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
    if w <= 0 || h <= 0 {
        return;
    }
    let info = bitmap_info(w, h);
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return;
        }
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bitmap.is_null() {
            let old = SelectObject(dc, bitmap);
            if PrintWindow(host, dc, RENDER_FULL_CONTENT) != 0 {
                GdiFlush();
                let captured =
                    std::slice::from_raw_parts(bits.cast::<u32>(), w as usize * h as usize);
                for screen in screens {
                    overlay(screen, captured, &bounds);
                }
            }
            SelectObject(dc, old);
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
    }
}

/// Copies captured pixels onto a monitor image. Pure black means "nothing was
/// drawn here", so the wallpaper underneath is kept.
fn overlay(screen: &mut Screen, captured: &[u32], bounds: &RECT) {
    let [left, top, right, bottom] = screen.area;
    let width = right - left;
    for y in top.max(bounds.top)..bottom.min(bounds.bottom) {
        for x in left.max(bounds.left)..right.min(bounds.right) {
            let from = (y - bounds.top) * (bounds.right - bounds.left) + (x - bounds.left);
            let pixel = captured[from as usize] & 0x00ff_ffff;
            if pixel != 0 {
                screen.pixels[((y - top) * width + (x - left)) as usize] = pixel;
            }
        }
    }
}

/// A 32-bit, top-down bitmap description.
fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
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

fn pad_for(scale: f32) -> usize {
    (96.0 * scale).round() as usize
}

fn render(background: &[u32], w: usize, h: usize, scale: f32) -> Vec<u32> {
    let look = appearance::current();
    let pad = pad_for(scale);
    let base = glass::Glass::default();
    let mut pixels = glass::render(
        background,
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
    pixels
}

/// Draws the glass background. Returns false if no wallpaper is available yet.
pub fn paint(window: HWND, dc: HDC, rect: RECT, dragging: bool) -> bool {
    let (w, h) = (rect.right.max(0) as usize, rect.bottom.max(0) as usize);
    let mut bounds = RECT::default();
    if w == 0 || h == 0 || unsafe { GetWindowRect(window, &mut bounds) } == 0 {
        return false;
    }
    let dpi = unsafe { GetDpiForWindow(window) }.max(96);
    let scale = dpi as f32 / 96.0;
    if LIVE.get() == window as usize {
        // Half resolution on high-DPI screens keeps each frame quick.
        let shrink = if dpi >= 144 { 2 } else { 1 };
        let (sw, sh) = (w.div_ceil(shrink), h.div_ceil(shrink));
        let scale = scale / shrink as f32;
        let pad = pad_for(scale);
        if let Some(background) = capture(&bounds, pad, shrink, sw + 2 * pad, sh + 2 * pad) {
            let pixels = render(&background, sw, sh, scale);
            let info = bitmap_info(sw as i32, sh as i32);
            unsafe {
                SetStretchBltMode(dc, HALFTONE);
                return StretchDIBits(
                    dc,
                    0,
                    0,
                    (sw * shrink) as i32,
                    (sh * shrink) as i32,
                    0,
                    0,
                    sw as i32,
                    sh as i32,
                    pixels.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                ) != 0;
            }
        }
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
            let pad = pad_for(scale);
            let Some(background) = crop(&bounds, w, h, pad) else {
                return false;
            };
            let pixels = render(&background, w, h, scale);
            cache.insert(id, (key, pixels));
        }
        let pixels = &cache[&id].1;
        let info = bitmap_info(rect.right, rect.bottom);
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
