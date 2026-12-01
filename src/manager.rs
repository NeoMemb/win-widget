use std::cell::{Cell, RefCell};
use std::io;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Receiver, TryRecvError};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use crate::appearance::{self, OPACITIES};
use crate::clock::{
    LABELS, change_appearance, draw_display, draw_text, layout_locked, toggle_layout_lock,
    toggle_widget, visibility,
};
use crate::icons::{app_icon, draw_widget_icon};
use crate::update::{self, Available, Event};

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

thread_local! {
    static SETTINGS_OPEN: Cell<bool> = const { Cell::new(false) };
}

enum UpdateState {
    Idle,
    Pending(Receiver<Event>),
    Available(Available),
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
            hbrBackground: (COLOR_WINDOW + 1) as _,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            CLASS,
            w!("DeskTiles"),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_OVERLAPPED,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            620,
            519,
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
                w!("More transparent"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            (
                1,
                w!("BUTTON"),
                LABELS[0],
                WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            ),
            (
                2,
                w!("BUTTON"),
                LABELS[1],
                WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            ),
            (
                3,
                w!("BUTTON"),
                LABELS[2],
                WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            ),
            (
                LOCK,
                w!("BUTTON"),
                w!("Lock widget layout"),
                WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            ),
            (UPDATE, w!("BUTTON"), w!("Check for updates"), WS_TABSTOP),
            (UPDATE_STATUS, w!("STATIC"), w!(""), 0),
            (CLOSE, w!("BUTTON"), w!("Close"), WS_TABSTOP),
            (EXIT, w!("BUTTON"), w!("Exit DeskTiles"), WS_TABSTOP),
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
        let dpi = GetDpiForWindow(window).max(96) as i32;
        SetWindowPos(
            window,
            null_mut(),
            0,
            0,
            620 * dpi / 96,
            519 * dpi / 96,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let small_icon = app_icon(16);
        if !small_icon.is_null() {
            SendMessageW(window, WM_SETICON, ICON_SMALL as usize, small_icon as isize);
        }
        layout(window);
        sync(window);
        switch_page(window, false);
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
    repaint(window);
    unsafe {
        SendDlgItemMessageW(
            window,
            LOCK as i32,
            BM_SETCHECK,
            usize::from(layout_locked()),
            0,
        )
    };
    let mask = visibility();
    for index in 0..LABELS.len() {
        let checked = usize::from(mask & (1 << index) != 0);
        unsafe { SendDlgItemMessageW(window, index as i32 + 1, BM_SETCHECK, checked, 0) };
    }
}

fn layout(window: HWND) {
    let dpi = unsafe { GetDpiForWindow(window) }.max(96) as i32;
    let scale = |value| value * dpi / 96;
    for (id, x, y, width, height) in [
        (DESKTOP, 14, 70, 130, 36),
        (SETTINGS, 14, 112, 130, 36),
        (1, 252, 90, 330, 25),
        (2, 252, 160, 330, 25),
        (3, 252, 230, 330, 25),
        (LOCK, 188, 308, 382, 28),
        (LIGHT, 188, 111, 94, 32),
        (DARK, 290, 111, 94, 32),
        (OPAQUE, 188, 224, 94, 32),
        (GLASS, 290, 224, 94, 32),
        (CLEAR, 392, 224, 146, 32),
        (UPDATE, 188, 311, 164, 32),
        (UPDATE_STATUS, 188, 355, 400, 47),
        (CLOSE, 380, 433, 94, 32),
        (EXIT, 484, 433, 116, 32),
    ] {
        unsafe {
            MoveWindow(
                GetDlgItem(window, id as i32),
                scale(x),
                scale(y),
                scale(width),
                scale(height),
                1,
            )
        };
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
        WM_DRAWITEM => unsafe {
            draw_button(window, &*(lparam as *const DRAWITEMSTRUCT));
            return 1;
        },
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => unsafe {
            let dc = wparam as HDC;
            let palette = appearance::current().palette();
            let id = GetDlgCtrlID(lparam as HWND);
            let background = if (1..=3).contains(&id) {
                palette.surface
            } else {
                palette.background
            };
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
        },
        WM_COMMAND => match wparam & 0xffff {
            id @ 1..=3 => {
                toggle_widget(id - 1);
            }
            CLOSE => {
                unsafe { ShowWindow(window, SW_HIDE) };
            }
            LOCK => toggle_layout_lock(),
            DESKTOP => switch_page(window, false),
            SETTINGS => switch_page(window, true),
            LIGHT | DARK => change_appearance(appearance::Appearance {
                light: wparam & 0xffff == LIGHT,
                ..appearance::current()
            }),
            id @ OPAQUE..=CLEAR => change_appearance(appearance::Appearance {
                opacity: OPACITIES[id - OPAQUE],
                ..appearance::current()
            }),
            UPDATE => update_button(window),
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

fn switch_page(window: HWND, settings: bool) {
    SETTINGS_OPEN.set(settings);
    unsafe {
        for id in [1, 2, 3, LOCK] {
            ShowWindow(
                GetDlgItem(window, id as i32),
                if settings { SW_HIDE } else { SW_SHOW },
            );
        }
        for id in [LIGHT, DARK, OPAQUE, GLASS, CLEAR, UPDATE, UPDATE_STATUS] {
            ShowWindow(
                GetDlgItem(window, id as i32),
                if settings { SW_SHOW } else { SW_HIDE },
            );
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
    let palette = appearance::current().palette();
    let current = appearance::current();
    let selected = match item.CtlID as usize {
        DESKTOP => !SETTINGS_OPEN.get(),
        SETTINGS => SETTINGS_OPEN.get(),
        LIGHT => current.light,
        DARK => !current.light,
        id @ OPAQUE..=CLEAR => current.opacity == OPACITIES[id - OPAQUE],
        _ => false,
    };
    let dc = item.hDC;
    let dpi = unsafe { GetDpiForWindow(window) }.max(96) as i32;
    let scale = |value| value * dpi / 96;
    fill(
        dc,
        &item.rcItem,
        if selected {
            palette.edge
        } else {
            palette.sidebar
        },
    );
    let mut label = [0_u16; 32];
    let length = unsafe { GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32) };
    unsafe { SetBkMode(dc, TRANSPARENT as i32) };
    draw_text(
        dc,
        item.rcItem.left + scale(12),
        item.rcItem.top + scale(8),
        scale(14),
        palette.text,
        &String::from_utf16_lossy(&label[..length.max(0) as usize]),
    );
    if item.itemState & ODS_FOCUS != 0 {
        unsafe { DrawFocusRect(dc, &item.rcItem) };
    }
}

fn paint(window: HWND) {
    let dpi = unsafe { GetDpiForWindow(window) }.max(96) as i32;
    let scale = |value| value * dpi / 96;
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut paint);
        let palette = appearance::current().palette();
        let mut client = RECT::default();
        GetClientRect(window, &mut client);
        fill(dc, &client, palette.background);
        fill(
            dc,
            &RECT {
                right: scale(158),
                ..client
            },
            palette.sidebar,
        );
        SetBkMode(dc, TRANSPARENT as i32);
        draw_display(
            dc,
            scale(20),
            scale(24),
            scale(21),
            palette.text,
            "DeskTiles",
        );

        if SETTINGS_OPEN.get() {
            draw_display(
                dc,
                scale(188),
                scale(20),
                scale(29),
                palette.text,
                "Settings",
            );
            draw_text(dc, scale(188), scale(78), scale(17), palette.text, "Theme");
            draw_text(
                dc,
                scale(188),
                scale(165),
                scale(17),
                palette.text,
                "Widget transparency",
            );
            draw_text(
                dc,
                scale(188),
                scale(190),
                scale(14),
                palette.muted,
                "Choose how much wallpaper shows through the tiles.",
            );
            draw_text(
                dc,
                scale(188),
                scale(277),
                scale(17),
                palette.text,
                "Updates",
            );
        } else {
            draw_display(
                dc,
                scale(188),
                scale(20),
                scale(29),
                palette.text,
                "Desktop widgets",
            );
            draw_text(
                dc,
                scale(188),
                scale(53),
                scale(14),
                palette.muted,
                "Hover over a tile to unlock the layout, then drag it.",
            );
            for (index, caption) in [
                "West Africa Time",
                "Eastern Time · EST / EDT",
                "Calendar date in Lagos",
            ]
            .into_iter()
            .enumerate()
            {
                let top = 84 + index as i32 * 70;
                let bounds = RECT {
                    left: scale(188),
                    top: scale(top),
                    right: scale(600),
                    bottom: scale(top + 60),
                };
                fill(dc, &bounds, palette.surface);
                draw_widget_icon(
                    dc,
                    index,
                    scale(205),
                    scale(top + 15),
                    scale(29),
                    palette.accent[index],
                );
                draw_text(
                    dc,
                    scale(272),
                    scale(top + 33),
                    scale(13),
                    palette.muted,
                    caption,
                );
            }
        }
        EndPaint(window, &paint);
    }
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
        Event::Current => status(window, "No newer signed update is available."),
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
