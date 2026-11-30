use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use crate::clock::{LABELS, toggle_widget, visibility};

const CLASS: windows_sys::core::PCWSTR = w!("DeskTilesManager");
const SHOW_MANAGER: u32 = WM_APP + 1;
const CLOSE: usize = 4;
const EXIT: usize = 5;

pub fn create(instance: HINSTANCE) -> io::Result<HWND> {
    unsafe {
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: CLASS,
            lpfnWndProc: Some(window_proc),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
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
            360,
            255,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        let controls = [
            (0, w!("STATIC"), w!("Show on desktop"), 0),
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
            360 * dpi / 96,
            255 * dpi / 96,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        layout(window);
        sync(window);
        Ok(window)
    }
}

pub fn request_show() {
    unsafe {
        let window = FindWindowW(CLASS, null());
        if !window.is_null() {
            let mut process = 0;
            GetWindowThreadProcessId(window, &mut process);
            if process != 0 {
                AllowSetForegroundWindow(process);
            }
            PostMessageW(window, SHOW_MANAGER, 0, 0);
        }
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
        (0, 20, 18, 300, 24),
        (1, 20, 48, 300, 26),
        (2, 20, 80, 300, 26),
        (3, 20, 112, 300, 26),
        (CLOSE, 20, 159, 95, 30),
        (EXIT, 126, 159, 130, 30),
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
            EXIT => unsafe { PostQuitMessage(0) },
            _ => {}
        },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}
