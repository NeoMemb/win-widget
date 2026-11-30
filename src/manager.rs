use std::cell::RefCell;
use std::io;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Receiver, TryRecvError};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use crate::clock::{
    LABELS, draw_text, layout_locked, toggle_layout_lock, toggle_widget, visibility,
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
            432,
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
            432 * dpi / 96,
            519 * dpi / 96,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let small_icon = app_icon(16);
        if !small_icon.is_null() {
            SendMessageW(window, WM_SETICON, ICON_SMALL as usize, small_icon as isize);
        }
        layout(window);
        sync(window);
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
        (1, 76, 83, 300, 24),
        (2, 76, 153, 300, 24),
        (3, 76, 223, 300, 24),
        (LOCK, 24, 294, 370, 26),
        (UPDATE, 24, 329, 164, 30),
        (UPDATE_STATUS, 24, 369, 382, 43),
        (CLOSE, 188, 433, 90, 30),
        (EXIT, 288, 433, 118, 30),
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
            UPDATE => update_button(window),
            EXIT => unsafe { PostQuitMessage(0) },
            _ => {}
        },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

fn paint(window: HWND) {
    let dpi = unsafe { GetDpiForWindow(window) }.max(96) as i32;
    let scale = |value| value * dpi / 96;
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut paint);
        SetBkMode(dc, TRANSPARENT as i32);
        let text = GetSysColor(COLOR_WINDOWTEXT);
        let accent = GetSysColor(COLOR_HIGHLIGHT);
        draw_text(dc, scale(24), scale(16), scale(27), text, "Desktop widgets");
        draw_text(
            dc,
            scale(24),
            scale(49),
            scale(14),
            text,
            "Choose which widgets appear on your desktop.",
        );

        for (index, caption) in [
            "West Africa Time",
            "Eastern Time · EST / EDT",
            "Calendar date in Lagos",
        ]
        .into_iter()
        .enumerate()
        {
            let top = 77 + index as i32 * 70;
            let bounds = RECT {
                left: scale(24),
                top: scale(top),
                right: scale(406),
                bottom: scale(top + 60),
            };
            FrameRect(dc, &bounds, GetSysColorBrush(COLOR_3DSHADOW));
            draw_widget_icon(dc, index, scale(37), scale(top + 17), scale(24), accent);
            draw_text(dc, scale(95), scale(top + 32), scale(13), text, caption);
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
