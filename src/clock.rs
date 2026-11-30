use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetSystemTime;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const EXIT_CLOCK: usize = 1;
const TIMER: usize = 1;

pub fn run() -> io::Result<()> {
    // Local mutexes are scoped to the signed-in Windows session.
    let instance_lock = unsafe { CreateMutexW(null(), 0, w!("Local\\DeskTiles.Clock")) };
    if instance_lock.is_null() {
        return Err(io::Error::last_os_error());
    }
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let result = if already_running { Ok(()) } else { run_clock() };
    unsafe { CloseHandle(instance_lock) };
    result
}

fn run_clock() -> io::Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let class = w!("DeskTilesClock");
        let window_class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: class,
            lpfnWndProc: Some(window_proc),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&window_class) == 0 {
            return Err(io::Error::last_os_error());
        }

        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!("DeskTiles Lagos clock"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }

        position_clock(window);
        place_above_desktop(window);
        if SetTimer(window, TIMER, 250, None) == 0 {
            let error = io::Error::last_os_error();
            DestroyWindow(window);
            return Err(error);
        }

        let mut message = MSG::default();
        loop {
            match GetMessageW(&mut message, null_mut(), 0, 0) {
                -1 => return Err(io::Error::last_os_error()),
                0 => return Ok(()),
                _ => {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

pub fn report_error(error: &io::Error) {
    let message: Vec<u16> = format!("DeskTiles could not start.\n{error}")
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe { MessageBoxW(null_mut(), message.as_ptr(), w!("DeskTiles"), MB_ICONERROR) };
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TIMER if wparam == TIMER => {
            place_above_desktop(window);
            unsafe { InvalidateRect(window, null(), 0) };
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => position_clock(window),
        WM_PAINT => paint_clock(window),
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_RBUTTONUP => show_menu(window),
        WM_CLOSE => {
            unsafe { DestroyWindow(window) };
        }
        WM_DESTROY => unsafe {
            KillTimer(window, TIMER);
            PostQuitMessage(0);
        },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

fn position_clock(window: HWND) {
    unsafe {
        let mut work_area = RECT::default();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work_area as *mut RECT).cast(), 0) == 0 {
            return;
        }
        let dpi = GetDpiForWindow(window).max(96) as i32;
        let scale = |pixels| pixels * dpi / 96;
        SetWindowPos(
            window,
            null_mut(),
            work_area.right - scale(288),
            work_area.top + scale(32),
            scale(256),
            scale(112),
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

fn place_above_desktop(window: HWND) {
    unsafe {
        let desktop = GetShellWindow();
        if desktop.is_null() || IsWindowVisible(desktop) == 0 {
            if IsWindowVisible(window) != 0 {
                ShowWindow(window, SW_HIDE);
            }
            return;
        }

        // Re-read the shell and its neighbor after Show Desktop or an Explorer restart.
        let previous = GetWindow(desktop, GW_HWNDPREV);
        if previous == window && IsWindowVisible(window) != 0 && IsIconic(window) == 0 {
            return;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_SHOWNOACTIVATE);
        }
        let insert_after = if previous.is_null()
            || previous == window
            || GetWindowLongW(previous, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0
        {
            HWND_TOP
        } else {
            previous
        };
        SetWindowPos(
            window,
            insert_after,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
        );
    }
}

fn paint_clock(window: HWND) {
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut paint);
        let mut rect = RECT::default();
        GetClientRect(window, &mut rect);
        SetDCBrushColor(dc, 0x0030_2418);
        FillRect(dc, &rect, GetStockObject(DC_BRUSH));
        SetBkMode(dc, TRANSPARENT as i32);

        let dpi = GetDpiForWindow(window).max(96) as i32;
        let scale = |pixels| pixels * dpi / 96;
        draw_text(
            dc,
            scale(18),
            scale(14),
            scale(14),
            0x00fa_d8aa,
            "LAGOS  ·  WAT",
        );

        let mut utc = SYSTEMTIME::default();
        GetSystemTime(&mut utc);
        let time = format!(
            "{:02}:{:02}:{:02}",
            (utc.wHour + 1) % 24,
            utc.wMinute,
            utc.wSecond
        );
        draw_text(dc, scale(18), scale(40), scale(40), 0x00ff_ffff, &time);
        EndPaint(window, &paint);
    }
}

fn draw_text(dc: HDC, x: i32, y: i32, size: i32, color: COLORREF, text: &str) {
    let text: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let font = CreateFontW(
            -size,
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
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            w!("Segoe UI"),
        );
        let old_font = if font.is_null() {
            null_mut()
        } else {
            SelectObject(dc, font)
        };
        SetTextColor(dc, color);
        TextOutW(dc, x, y, text.as_ptr(), text.len() as i32);
        if !font.is_null() {
            SelectObject(dc, old_font);
            DeleteObject(font);
        }
    }
}

fn show_menu(window: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, EXIT_CLOCK, w!("Exit DeskTiles"));
        let mut point = POINT::default();
        if GetCursorPos(&mut point) != 0 {
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                window,
                null(),
            );
            if command as usize == EXIT_CLOCK {
                PostMessageW(window, WM_CLOSE, 0, 0);
            }
        }
        DestroyMenu(menu);
    }
}
