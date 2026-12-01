use windows_sys::Win32::Foundation::{COLORREF, POINT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, HICON, LR_DEFAULTCOLOR,
};

const ICO: &[u8] = include_bytes!("../assets/desktiles.ico");

#[repr(C, align(4))]
struct IconBytes {
    padding: [u8; 2],
    file: [u8; ICO.len()],
}

static APP_ICON: IconBytes = IconBytes {
    padding: [0; 2],
    file: *include_bytes!("../assets/desktiles.ico"),
};

pub fn app_icon(size: i32) -> HICON {
    // The single image starts at byte 22. Padding aligns the resource for Win32.
    let icon = &APP_ICON.file[22..];
    unsafe {
        CreateIconFromResourceEx(
            icon.as_ptr(),
            icon.len() as u32,
            1,
            0x0003_0000,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
    }
}

pub fn draw_widget_icon(dc: HDC, index: usize, x: i32, y: i32, size: i32, color: COLORREF) {
    let point = |px, py| POINT {
        x: x + px * size / 24,
        y: y + py * size / 24,
    };
    let line = |coordinates: &[(i32, i32)]| {
        let mut points = [POINT::default(); 3];
        for ((px, py), target) in coordinates.iter().zip(&mut points) {
            *target = point(*px, *py);
        }
        unsafe { Polyline(dc, points.as_ptr(), coordinates.len() as i32) };
    };
    unsafe {
        let pen = CreatePen(PS_SOLID, (size / 12).max(1), color);
        if pen.is_null() {
            return;
        }
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let start = point(3, 3);
        let end = point(22, 22);
        match index {
            0 => {
                Ellipse(dc, start.x, start.y, end.x, end.y);
                line(&[(12, 7), (12, 12), (16, 14)]);
            }
            1 => {
                Ellipse(dc, start.x, start.y, end.x, end.y);
                let west = point(8, 3);
                let east = point(17, 22);
                Ellipse(dc, west.x, west.y, east.x, east.y);
                line(&[(3, 12), (21, 12)]);
            }
            _ => {
                let top = point(3, 5);
                RoundRect(
                    dc,
                    top.x,
                    top.y,
                    end.x,
                    end.y,
                    (size / 6).max(1),
                    (size / 6).max(1),
                );
                line(&[(8, 2), (8, 8)]);
                line(&[(17, 2), (17, 8)]);
                line(&[(4, 11), (21, 11)]);
                line(&[(8, 16), (12, 16)]);
            }
        }
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
    }
}

pub fn draw_lock(dc: HDC, x: i32, y: i32, size: i32, color: COLORREF, locked: bool) {
    let n = |value| value * size / 24;
    unsafe {
        let pen = CreatePen(PS_SOLID, n(2).max(1), color);
        if pen.is_null() {
            return;
        }
        let previous = SelectObject(dc, pen);
        let brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        RoundRect(dc, x + n(4), y + n(10), x + n(20), y + n(23), n(4), n(4));
        let left = if locked { 7 } else { 11 };
        RoundRect(
            dc,
            x + n(left),
            y + n(2),
            x + n(left + 10),
            y + n(11),
            n(6),
            n(6),
        );
        MoveToEx(dc, x + n(12), y + n(15), std::ptr::null_mut());
        LineTo(dc, x + n(12), y + n(19));
        SelectObject(dc, brush);
        SelectObject(dc, previous);
        DeleteObject(pen);
    }
}
