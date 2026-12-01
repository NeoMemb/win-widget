use std::cell::Cell;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{FILETIME, RECT};
use windows_sys::Win32::Graphics::Gdi::HDC;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;

use crate::appearance::Palette;
use crate::clock::{draw_display, draw_text};
use crate::icons::{draw_widget_icon, rounded_surface};

pub const INDEX: usize = 4;

#[derive(Clone, Copy, Default)]
struct Metrics {
    cpu: Option<u32>,
    memory: Option<u32>,
    disk: Option<u32>,
}

thread_local! {
    static CPU_TIMES: Cell<Option<[u64; 3]>> = const { Cell::new(None) };
    static METRICS: Cell<Metrics> = const {
        Cell::new(Metrics { cpu: None, memory: None, disk: None })
    };
}

pub fn reset_cpu() {
    CPU_TIMES.set(None);
}

pub fn sample() {
    METRICS.set(Metrics {
        cpu: cpu_usage(),
        memory: memory_usage(),
        disk: disk_usage(),
    });
}

fn percent(used: u64, total: u64) -> Option<u32> {
    (total != 0).then(|| ((u128::from(used.min(total)) * 100) / u128::from(total)) as u32)
}

fn cpu_usage() -> Option<u32> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        reset_cpu();
        return None;
    }
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    let current = [ticks(idle), ticks(kernel), ticks(user)];
    let previous = CPU_TIMES.replace(Some(current))?;
    let idle = current[0].checked_sub(previous[0])?;
    let kernel = current[1].checked_sub(previous[1])?;
    let user = current[2].checked_sub(previous[2])?;
    let total = kernel + user;
    percent(total.saturating_sub(idle), total)
}

fn memory_usage() -> Option<u32> {
    let mut memory = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut memory) } == 0 {
        return None;
    }
    percent(
        memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys),
        memory.ullTotalPhys,
    )
}

fn disk_usage() -> Option<u32> {
    let mut root: Vec<u16> = std::env::var_os("SystemDrive")?.encode_wide().collect();
    root.extend([u16::from(b'\\'), 0]);
    let mut total = 0;
    let mut free = 0;
    if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), &mut total, &mut free) } == 0 {
        return None;
    }
    percent(total.saturating_sub(free), total)
}

pub fn paint(dc: HDC, palette: &Palette, dpi: i32) {
    let scale = |value| value * dpi / 96;
    let rect = |x, y, width, height| RECT {
        left: scale(x),
        top: scale(y),
        right: scale(x + width),
        bottom: scale(y + height),
    };
    let accent = palette.accent[INDEX];
    let metrics = METRICS.get();
    rounded_surface(
        dc,
        rect(18, 19, 34, 34),
        scale(12),
        palette.sidebar,
        palette.edge,
    );
    draw_widget_icon(dc, INDEX, scale(24), scale(25), scale(22), accent);
    draw_display(dc, scale(62), scale(18), scale(20), palette.text, "System");
    draw_text(
        dc,
        scale(63),
        scale(42),
        scale(11),
        palette.muted,
        "Resource usage",
    );

    for (index, (label, value, color)) in [
        ("CPU", metrics.cpu, accent),
        ("RAM", metrics.memory, palette.accent[1]),
        ("System disk", metrics.disk, palette.accent[2]),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 18 + index as i32 * 112;
        rounded_surface(
            dc,
            rect(x, 70, 100, 88),
            scale(15),
            palette.sidebar,
            palette.edge,
        );
        let value_text = value.map_or_else(|| "—".into(), |value| format!("{value}%"));
        draw_text(
            dc,
            scale(x + 11),
            scale(80),
            scale(12),
            palette.muted,
            label,
        );
        draw_display(
            dc,
            scale(x + 10),
            scale(99),
            scale(27),
            palette.text,
            &value_text,
        );
        rounded_surface(
            dc,
            rect(x + 11, 139, 78, 6),
            scale(6),
            palette.edge,
            palette.edge,
        );
        if let Some(value) = value.filter(|&value| value > 0) {
            let width = (78 * value as i32 / 100).max(2);
            rounded_surface(dc, rect(x + 11, 139, width, 6), scale(6), color, color);
        }
    }
}
