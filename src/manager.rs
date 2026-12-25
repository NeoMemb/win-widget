use std::cell::{Cell, RefCell};
use std::io;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Receiver, TryRecvError};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use crate::appearance::{self, OPACITIES};
use crate::clock::{
    LABELS, buffered_paint, change_appearance, draw_display, draw_text, layout_locked,
    toggle_layout_lock, toggle_widget, visibility,
};
use crate::icons::{app_icon, draw_lock, draw_widget_icon, rounded_surface};
use crate::update::{self, Available, Event};
use crate::{layout_preview, world_clock};

const CLASS: windows_sys::core::PCWSTR = w!("DeskTilesManager");
const SHOW_MANAGER: u32 = WM_APP + 1;
const CLOSE: usize = 4;
const EXIT: usize = 5;
const LOCK: usize = 6;
const UPDATE: usize = 7;
const UPDATE_STATUS: usize = 8;
const UPDATE_TIMER: usize = 2;
const DESKTOP: usize = 9;
const SETTINGS: usize = 10;
const LIGHT: usize = 11;
const DARK: usize = 12;
const OPAQUE: usize = 13;
const GLASS: usize = 14;
const CLEAR: usize = 15;
const MUSIC: usize = 16;
const SYSTEM: usize = 17;
const LAYOUT: usize = 18;
const CLOCK_ONE: usize = 19;
const CLOCK_TWO: usize = 20;
const SHORTCUT: usize = 21;
const SPEED: usize = 22;
const WIDGETS: [usize; 6] = [1, 2, 3, MUSIC, SYSTEM, SPEED];

thread_local! {
    static STATUS_FONT: Cell<HFONT> = const { Cell::new(null_mut()) };
    static PAGE: Cell<usize> = const { Cell::new(DESKTOP) };
}

enum UpdateState {
    Idle,
    Pending(Receiver<Event>),
    Available(Available),
    Manual(semver::Version),
}

thread_local! {
    static UPDATE_STATE: RefCell<UpdateState> = const { RefCell::new(UpdateState::Idle) };
}

pub fn create(instance: HINSTANCE) -> io::Result<HWND> {
    unsafe {
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: CLASS,
            lpfnWndProc: Some(window_proc),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: app_icon(32),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            CLASS,
            w!("DeskTiles"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            940,
            680,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        let controls = [
            (
                DESKTOP,
                w!("BUTTON"),
                w!("Desktop"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                SETTINGS,
                w!("BUTTON"),
                w!("Settings"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                LAYOUT,
                w!("BUTTON"),
                w!("Layout"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                CLOCK_ONE,
                w!("BUTTON"),
                w!("Clock 1"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                CLOCK_TWO,
                w!("BUTTON"),
                w!("Clock 2"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                LIGHT,
                w!("BUTTON"),
                w!("Light"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                DARK,
                w!("BUTTON"),
                w!("Dark"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                OPAQUE,
                w!("BUTTON"),
                w!("Solid"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                GLASS,
                w!("BUTTON"),
                w!("Glass"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                CLEAR,
                w!("BUTTON"),
                w!("Clear"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (1, w!("BUTTON"), LABELS[0], WS_TABSTOP | BS_OWNERDRAW as u32),
            (2, w!("BUTTON"), LABELS[1], WS_TABSTOP | BS_OWNERDRAW as u32),
            (3, w!("BUTTON"), LABELS[2], WS_TABSTOP | BS_OWNERDRAW as u32),
            (
                MUSIC,
                w!("BUTTON"),
                LABELS[3],
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                SYSTEM,
                w!("BUTTON"),
                LABELS[4],
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                SPEED,
                w!("BUTTON"),
                LABELS[5],
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                LOCK,
                w!("BUTTON"),
                w!("Lock widget layout"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                UPDATE,
                w!("BUTTON"),
                w!("Check for updates"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                SHORTCUT,
                w!("BUTTON"),
                w!("Create Start menu shortcut"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (UPDATE_STATUS, w!("STATIC"), w!(""), 0),
            (
                CLOSE,
                w!("BUTTON"),
                w!("Close"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                EXIT,
                w!("BUTTON"),
                w!("Exit DeskTiles"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
        ];
        for (id, class, title, style) in controls {
            let control = CreateWindowExW(
                0,
                class,
                title,
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                0,
                0,
                window,
                id as HMENU,
                instance,
                null(),
            );
            if control.is_null() {
                return Err(io::Error::last_os_error());
            }
            SendMessageW(
                control,
                WM_SETFONT,
                GetStockObject(DEFAULT_GUI_FONT) as usize,
                0,
            );
        }
        size_initial_window(window);
        let small_icon = app_icon(16);
        if !small_icon.is_null() {
            SendMessageW(window, WM_SETICON, ICON_SMALL as usize, small_icon as isize);
        }
        layout(window);
        update_font(window);
        sync(window);
        switch_page(window, DESKTOP);
        status(window, concat!("DeskTiles ", env!("CARGO_PKG_VERSION")));
        Ok(window)
    }
}

pub fn request_show() -> bool {
    unsafe {
        let window = FindWindowW(CLASS, null());
        if window.is_null() {
            return false;
        }
        let mut process = 0;
        GetWindowThreadProcessId(window, &mut process);
        if process != 0 {
            AllowSetForegroundWindow(process);
        }
        PostMessageW(window, SHOW_MANAGER, 0, 0) != 0
    }
}

pub fn show(window: HWND) {
    unsafe {
        let command = if IsIconic(window) != 0 {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        ShowWindow(window, command);
        SetForegroundWindow(window);
    }
}

pub fn sync(window: HWND) {
    let dark = i32::from(!appearance::current().light);
    unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            std::mem::size_of_val(&dark) as u32,
        );
    }
    let mask = visibility();
    for (index, id) in WIDGETS.into_iter().enumerate() {
        let action = if mask & (1 << index) != 0 {
            "Hide"
        } else {
            "Show"
        };
        let label: Vec<u16> = format!("{action} {}", crate::clock::widget_name(index))
            .encode_utf16()
            .chain([0])
            .collect();
        unsafe { SetDlgItemTextW(window, id as i32, label.as_ptr()) };
    }
    for (index, id) in [CLOCK_ONE, CLOCK_TWO].into_iter().enumerate() {
        let label: Vec<u16> = format!("Clock {}: {}", index + 1, world_clock::city(index))
            .encode_utf16()
            .chain([0])
            .collect();
        unsafe { SetDlgItemTextW(window, id as i32, label.as_ptr()) };
    }
    let lock = if layout_locked() {
        w!("Unlock layout")
    } else {
        w!("Lock layout")
    };
    unsafe { SetDlgItemTextW(window, LOCK as i32, lock) };
    repaint(window);
}

const MIN_WIDTH: i32 = 840;
const MIN_HEIGHT: i32 = 606;
const MARGIN: i32 = 36;
const GAP: i32 = 16;

struct Geometry {
    dpi: i32,
    width: i32,
    height: i32,
}

impl Geometry {
    fn new(window: HWND) -> Self {
        let dpi = unsafe { GetDpiForWindow(window) }.max(96) as i32;
        let mut rect = RECT::default();
        unsafe { GetClientRect(window, &mut rect) };
        Self {
            dpi,
            width: rect.right * 96 / dpi,
            height: rect.bottom * 96 / dpi,
        }
    }

    fn scale(&self, value: i32) -> i32 {
        value * self.dpi / 96
    }

    fn rect(&self, left: i32, top: i32, width: i32, height: i32) -> RECT {
        RECT {
            left: self.scale(left),
            top: self.scale(top),
            right: self.scale(left + width),
            bottom: self.scale(top + height),
        }
    }

    fn canvas(&self) -> RECT {
        self.rect(
            MARGIN,
            177,
            self.width - 2 * MARGIN,
            (self.height - 332).max(1),
        )
    }

    fn card(&self, index: usize) -> (i32, i32, i32) {
        let (columns, column, top) = if index < 3 {
            (3, index as i32, 180)
        } else {
            (3, index as i32 - 3, 331)
        };
        let width = (self.width - 2 * MARGIN - (columns - 1) * GAP) / columns;
        (MARGIN + column * (width + GAP), top, width)
    }
}

fn size_initial_window(window: HWND) {
    unsafe {
        let dpi = GetDpiForWindow(window).max(96) as i32;
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let area = info.rcWork;
            let width = (940 * dpi / 96).min(area.right - area.left);
            let height = (680 * dpi / 96).min(area.bottom - area.top);
            SetWindowPos(
                window,
                null_mut(),
                (area.left + area.right - width) / 2,
                (area.top + area.bottom - height) / 2,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

fn layout(window: HWND) {
    let g = Geometry::new(window);
    let footer = g.height - 63;
    let mid = g.width / 2 + 8;
    let mut controls = vec![
        (DESKTOP, g.width - 346, 22, 94, 36),
        (LAYOUT, g.width - 246, 22, 94, 36),
        (CLOCK_ONE, MARGIN, g.height - 138, 190, 36),
        (CLOCK_TWO, MARGIN + 202, g.height - 138, 190, 36),
        (SETTINGS, g.width - 144, 22, 108, 36),
        (LOCK, g.width - 194, 103, 158, 38),
        (LIGHT, MARGIN + 20, 235, 90, 36),
        (DARK, MARGIN + 118, 235, 90, 36),
        (OPAQUE, mid + 20, 235, 75, 36),
        (GLASS, mid + 103, 235, 75, 36),
        (CLEAR, mid + 186, 235, 75, 36),
        (UPDATE, MARGIN + 20, 396, 166, 38),
        (
            UPDATE_STATUS,
            MARGIN + 202,
            403,
            (g.width - 2 * MARGIN - 224).max(1),
            48,
        ),
        (SHORTCUT, g.width - 486, footer, 224, 38),
        (CLOSE, g.width - 252, footer, 94, 38),
        (EXIT, g.width - 148, footer, 112, 38),
    ];
    for (index, id) in WIDGETS.into_iter().enumerate() {
        let (x, top, width) = g.card(index);
        controls.push((id, x + 18, top + 90, (width - 36).max(1), 38));
    }
    for (id, x, y, width, height) in controls {
        let rect = g.rect(x, y, width, height);
        unsafe {
            let control = GetDlgItem(window, id as i32);
            if !control.is_null() {
                MoveWindow(
                    control,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    1,
                );
            }
        }
    }
}

fn update_font(window: HWND) {
    let g = Geometry::new(window);
    unsafe {
        let font = CreateFontW(
            -g.scale(14),
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            DEFAULT_PITCH as u32,
            w!("Segoe UI Variable Text"),
        );
        if !font.is_null() {
            SendDlgItemMessageW(window, UPDATE_STATUS as i32, WM_SETFONT, font as usize, 1);
            let old = STATUS_FONT.replace(font);
            if !old.is_null() {
                DeleteObject(old);
            }
        }
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        SHOW_MANAGER => show(window),
        WM_CLOSE => {
            unsafe { ShowWindow(window, SW_HIDE) };
        }
        WM_PAINT => paint(window),
        WM_LBUTTONDOWN if PAGE.get() == LAYOUT => {
            layout_preview::begin(window, Geometry::new(window).canvas())
        }
        WM_LBUTTONUP if PAGE.get() == LAYOUT => {
            layout_preview::finish(window, Geometry::new(window).canvas())
        }
        WM_MOUSEMOVE if layout_preview::moving() => layout_preview::refresh(window),
        WM_CAPTURECHANGED | WM_CANCELMODE => layout_preview::cancel(window),
        WM_ERASEBKGND => return 1,
        WM_SIZE => {
            if wparam as u32 != SIZE_MINIMIZED {
                layout(window);
                repaint(window);
            }
        }
        WM_GETMINMAXINFO => unsafe {
            let info = &mut *(lparam as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(window).max(96) as i32;
            info.ptMinTrackSize.x = MIN_WIDTH * dpi / 96;
            info.ptMinTrackSize.y = MIN_HEIGHT * dpi / 96;
        },
        WM_DRAWITEM => unsafe {
            draw_button(window, &*(lparam as *const DRAWITEMSTRUCT));
            return 1;
        },
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => unsafe {
            let dc = wparam as HDC;
            let palette = appearance::current().palette();
            let background = palette.surface;
            SetTextColor(dc, palette.text);
            SetBkColor(dc, background);
            SetDCBrushColor(dc, background);
            return GetStockObject(DC_BRUSH) as LRESULT;
        },
        WM_TIMER if wparam == UPDATE_TIMER => poll_update(window),
        WM_DPICHANGED => unsafe {
            let bounds = &*(lparam as *const RECT);
            SetWindowPos(
                window,
                null_mut(),
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            layout(window);
            update_font(window);
        },
        WM_COMMAND => match wparam & 0xffff {
            id @ (1..=3 | MUSIC | SYSTEM | SPEED) => {
                if let Some(index) = WIDGETS.iter().position(|&widget| widget == id) {
                    toggle_widget(index);
                }
            }
            CLOSE => {
                unsafe { ShowWindow(window, SW_HIDE) };
            }
            LOCK => toggle_layout_lock(),
            page @ (DESKTOP | SETTINGS | LAYOUT) => switch_page(window, page),
            id @ (CLOCK_ONE | CLOCK_TWO) => {
                match world_clock::choose(
                    window,
                    unsafe { GetDlgItem(window, id as i32) },
                    id - CLOCK_ONE,
                ) {
                    Ok(true) => {
                        crate::clock::update_clock_names();
                        sync(window);
                    }
                    Ok(false) => {}
                    Err(error) => {
                        crate::clock::show_error("Could not save the clock time zone.", &error)
                    }
                }
            }
            LIGHT | DARK => change_appearance(appearance::Appearance {
                light: wparam & 0xffff == LIGHT,
                ..appearance::current()
            }),
            id @ OPAQUE..=CLEAR => change_appearance(appearance::Appearance {
                opacity: OPACITIES[id - OPAQUE],
                ..appearance::current()
            }),
            UPDATE => update_button(window),
            SHORTCUT => match crate::shortcut::create() {
                Ok(()) => status(
                    window,
                    "Start menu shortcut created. Keep this EXE in its current folder.",
                ),
                Err(error) => status(window, &format!("Could not create shortcut: {error}")),
            },
            EXIT => unsafe { PostQuitMessage(0) },
            _ => {}
        },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

fn repaint(window: HWND) {
    if !window.is_null() {
        unsafe { RedrawWindow(window, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN) };
    }
}

pub fn refresh_layout(window: HWND) {
    if !window.is_null() && PAGE.get() == LAYOUT {
        layout_preview::refresh(window);
    }
}

fn switch_page(window: HWND, page: usize) {
    layout_preview::cancel(window);
    PAGE.set(page);
    unsafe {
        for (ids, show) in [
            (&WIDGETS[..], page == DESKTOP),
            (&[LOCK][..], page != SETTINGS),
            (
                &[
                    LIGHT,
                    DARK,
                    OPAQUE,
                    GLASS,
                    CLEAR,
                    UPDATE,
                    UPDATE_STATUS,
                    SHORTCUT,
                ][..],
                page == SETTINGS,
            ),
            (&[CLOCK_ONE, CLOCK_TWO][..], page == LAYOUT),
        ] {
            for &id in ids {
                ShowWindow(
                    GetDlgItem(window, id as i32),
                    if show { SW_SHOW } else { SW_HIDE },
                );
            }
        }
    }
    repaint(window);
}

fn fill(dc: HDC, bounds: &RECT, color: COLORREF) {
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, bounds, GetStockObject(DC_BRUSH));
    }
}

fn draw_button(window: HWND, item: &DRAWITEMSTRUCT) {
    let current = appearance::current();
    let palette = current.palette();
    let id = item.CtlID as usize;
    let selected = match id {
        DESKTOP | SETTINGS | LAYOUT => PAGE.get() == id,
        LIGHT => current.light,
        DARK => !current.light,
        id @ OPAQUE..=CLEAR => current.opacity == OPACITIES[id - OPAQUE],
        _ => false,
    };
    let is_in_panel = matches!(
        id,
        1..=3 | MUSIC | SYSTEM | SPEED | LIGHT | DARK | OPAQUE..=CLEAR | UPDATE
    );
    let dc = item.hDC;
    let g = Geometry::new(window);
    let accent = if current.light {
        0x00aa_5849
    } else {
        0x00eb_ac9f
    };
    let disabled = item.itemState & ODS_DISABLED != 0;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let primary = id == UPDATE && !disabled;
    let parent = if is_in_panel {
        palette.surface
    } else {
        palette.background
    };
    fill(dc, &item.rcItem, parent);
    let fill_color = if primary {
        accent
    } else if pressed || selected {
        palette.edge
    } else {
        palette.sidebar
    };
    let edge = if selected || item.itemState & ODS_FOCUS != 0 {
        accent
    } else {
        palette.edge
    };
    let font_color = if primary && !current.light {
        palette.background
    } else if disabled {
        palette.muted
    } else if primary {
        0x00ff_ffff
    } else {
        palette.text
    };
    rounded_surface(dc, item.rcItem, g.scale(16), fill_color, edge);

    let mut label = [0_u16; 64];
    let length = unsafe { GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32) };
    let lock = id == LOCK;
    let x = (item.rcItem.left + item.rcItem.right) / 2 + if lock { g.scale(9) } else { 0 };
    let y = (item.rcItem.top + item.rcItem.bottom - g.scale(18)) / 2;
    unsafe {
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextAlign(dc, TA_CENTER);
    }
    draw_text(
        dc,
        x,
        y,
        g.scale(14),
        font_color,
        &String::from_utf16_lossy(&label[..length.max(0) as usize]),
    );
    unsafe { SetTextAlign(dc, TA_LEFT) };
    if lock {
        draw_lock(
            dc,
            item.rcItem.left + g.scale(14),
            y - g.scale(2),
            g.scale(20),
            font_color,
            fill_color,
            layout_locked(),
        );
    }
}

fn paint(window: HWND) {
    let g = Geometry::new(window);
    let current = appearance::current();
    let palette = current.palette();
    buffered_paint(window, |dc, client| {
        let text = |x, y, size, value: &str| {
            draw_text(
                dc,
                g.scale(x),
                g.scale(y),
                g.scale(size),
                palette.muted,
                value,
            );
        };
        let heading = |x, y, size, value: &str| {
            draw_display(
                dc,
                g.scale(x),
                g.scale(y),
                g.scale(size),
                palette.text,
                value,
            );
        };
        let panel = |x, y, width, height| {
            rounded_surface(
                dc,
                g.rect(x, y, width, height),
                g.scale(28),
                palette.surface,
                palette.edge,
            );
        };
        fill(dc, &client, palette.background);
        unsafe { SetBkMode(dc, TRANSPARENT as i32) };
        let brand = g.rect(MARGIN, 23, 35, 35);
        rounded_surface(dc, brand, g.scale(18), palette.edge, palette.edge);
        for (x, y) in [(9, 9), (19, 9), (9, 19), (19, 19)] {
            let dot = g.rect(MARGIN + x, 23 + y, 7, 7);
            fill(dc, &dot, palette.text);
        }
        heading(MARGIN + 47, 26, 23, "DeskTiles");
        fill(
            dc,
            &g.rect(MARGIN, 76, g.width - 2 * MARGIN, 1),
            palette.edge,
        );
        fill(
            dc,
            &g.rect(MARGIN, g.height - 82, g.width - 2 * MARGIN, 1),
            palette.edge,
        );
        text(
            MARGIN,
            g.height - 51,
            13,
            concat!("Version ", env!("CARGO_PKG_VERSION")),
        );

        if PAGE.get() == SETTINGS {
            let mid = g.width / 2 + 8;
            let half = g.width / 2 - MARGIN - 8;
            heading(MARGIN, 99, 35, "Settings");
            panel(MARGIN, 173, half, 119);
            heading(MARGIN + 20, 193, 19, "Theme");
            panel(mid, 173, half, 119);
            heading(mid + 20, 193, 19, "Widget transparency");

            panel(MARGIN, 318, g.width - 2 * MARGIN, 151);
            heading(MARGIN + 20, 338, 19, "Software updates");
            text(
                MARGIN + 20,
                365,
                14,
                "Check for a newer version of DeskTiles.",
            );
        } else if PAGE.get() == LAYOUT {
            heading(MARGIN, 99, 35, "Layout");
            text(
                MARGIN,
                147,
                15,
                if layout_locked() {
                    "Unlock the layout to move widgets in this preview."
                } else {
                    "Drag a widget to move it on your desktop."
                },
            );
            layout_preview::paint(window, dc, g.canvas(), &palette);
        } else {
            let mask = visibility();
            heading(MARGIN, 99, 35, "Desktop");
            text(
                MARGIN,
                147,
                15,
                if layout_locked() {
                    "Unlock the layout to move your widgets."
                } else {
                    "Drag your widgets into position, then lock the layout."
                },
            );
            for (index, caption) in [
                "Clock 1",
                "Clock 2",
                "Calendar date in Lagos",
                "Music and playback",
                "CPU, memory, and system drive",
                "Internet speed test",
            ]
            .into_iter()
            .enumerate()
            {
                let (x, top, width) = g.card(index);
                panel(x, top, width, 138);
                let icon_bg = g.rect(x + 18, top + 15, 42, 42);
                rounded_surface(dc, icon_bg, g.scale(18), palette.sidebar, palette.edge);
                draw_widget_icon(
                    dc,
                    index,
                    g.scale(x + 27),
                    g.scale(top + 24),
                    g.scale(24),
                    palette.accent[index],
                );
                let visible = mask & (1 << index) != 0;
                text(
                    x + 70,
                    top + 44,
                    13,
                    if visible { "On desktop" } else { "Hidden" },
                );
                heading(x + 72, top + 21, 20, &crate::clock::widget_name(index));
                text(x + 18, top + 65, 13, caption);
            }
        }
    });
}

fn status(window: HWND, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe { SetDlgItemTextW(window, UPDATE_STATUS as i32, wide.as_ptr()) };
}

fn update_button(window: HWND) {
    let state = UPDATE_STATE.with(|state| state.replace(UpdateState::Idle));
    let receiver = match state {
        UpdateState::Idle => {
            status(window, "Checking for updates…");
            update::check()
        }
        UpdateState::Available(update) => {
            status(window, "Downloading the signed installer…");
            update::download(update)
        }
        UpdateState::Manual(version) => {
            let url: Vec<u16> = update::release_url(&version)
                .encode_utf16()
                .chain([0])
                .collect();
            unsafe {
                if ShellExecuteW(
                    window,
                    w!("open"),
                    url.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                ) as isize
                    <= 32
                {
                    status(window, "Could not open GitHub Releases in your browser.");
                }
                SetDlgItemTextW(window, UPDATE as i32, w!("Check for updates"));
            }
            return;
        }
        UpdateState::Pending(_) => {
            UPDATE_STATE.with(|slot| slot.replace(state));
            return;
        }
    };
    unsafe {
        if SetTimer(window, UPDATE_TIMER, 150, None) == 0 {
            status(window, "Could not start the update check. Try again.");
            return;
        }
        EnableWindow(GetDlgItem(window, UPDATE as i32), 0);
    }
    UPDATE_STATE.with(|slot| slot.replace(UpdateState::Pending(receiver)));
}

fn poll_update(window: HWND) {
    let event = UPDATE_STATE.with(|slot| {
        let state = slot.borrow();
        let UpdateState::Pending(receiver) = &*state else {
            return None;
        };
        match receiver.try_recv() {
            Ok(event) => Some(event),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Event::Failed("Update check ended. Try again.".into()))
            }
        }
    });
    let Some(event) = event else { return };
    if let Event::Status(text) = event {
        status(window, text);
        return;
    }
    unsafe {
        KillTimer(window, UPDATE_TIMER);
        SetDlgItemTextW(window, UPDATE as i32, w!("Check for updates"));
        EnableWindow(GetDlgItem(window, UPDATE as i32), 1);
    }
    UPDATE_STATE.with(|slot| slot.replace(UpdateState::Idle));
    match event {
        Event::Current => status(window, "You’re up to date on this release channel."),
        Event::NoReleases => status(window, "No releases are published for this channel."),
        Event::Manual { version, reason } => {
            status(window, &format!("Version {version} is available. {reason}"));
            unsafe { SetDlgItemTextW(window, UPDATE as i32, w!("Open release page")) };
            UPDATE_STATE.with(|slot| slot.replace(UpdateState::Manual(version)));
        }
        Event::Available(update) => {
            status(
                window,
                &format!("Version {} is available.", update.version()),
            );
            unsafe { SetDlgItemTextW(window, UPDATE as i32, w!("Install update")) };
            UPDATE_STATE.with(|slot| slot.replace(UpdateState::Available(update)));
        }
        Event::Ready(path) => match std::process::Command::new(path).arg("/S").spawn() {
            Ok(_) => status(
                window,
                "Installer started. DeskTiles will reopen after the update.",
            ),
            Err(error) => status(window, &format!("Could not launch installer: {error}")),
        },
        Event::Failed(error) => status(window, &error),
        Event::Status(_) => {}
    }
}
