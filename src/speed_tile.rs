//! The Speed test tile: saved results, run state, drawing, and input.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::appearance::Palette;
use crate::clock::{draw_display, draw_text, settings_path, write_setting};
use crate::icons::{draw_widget_icon, rounded_surface};
use crate::speed_test::{self, Config, Event, Failure, Measurement, Phase};

pub const INDEX: usize = 5;

const SETTING: &str = "speed";
// Logical pixels at 96 DPI: left, top, width, height.
const BUTTON: [i32; 4] = [266, 132, 80, 30];

#[derive(Clone, Copy)]
pub enum Action {
    Start,
    Stop,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Record {
    result: Measurement,
    recorded_at: u64,
}

/// Values measured so far in the current run.
#[derive(Clone, Copy, Default)]
struct Live {
    download: Option<f64>,
    upload: Option<f64>,
    latency: Option<f64>,
    jitter: Option<f64>,
}

struct Run {
    updates: Receiver<Event>,
    cancel: Arc<AtomicBool>,
    phase: Phase,
    fraction: f64,
    live: Live,
}

enum Status {
    Idle,
    Running(Run),
    Stopped,
    Failed(Failure),
}

struct State {
    status: Status,
    saved: Option<Record>,
    loaded: bool,
    auto_started: bool,
    age: String,
}

thread_local! {
    static STATE: RefCell<State> = const {
        RefCell::new(State {
            status: Status::Idle,
            saved: None,
            loaded: false,
            auto_started: false,
            age: String::new(),
        })
    };
}

/// Starts one test the first time the tile is visible in this app session.
/// Hiding the tile leaves a running test to finish.
pub fn set_visible(visible: bool) {
    STATE.with_borrow_mut(|state| {
        if !state.loaded {
            state.loaded = true;
            state.saved = settings_path(SETTING)
                .and_then(std::fs::read_to_string)
                .ok()
                .and_then(|data| decode(&data));
            state.age = age_label(state.saved, now());
        }
        if visible && !state.auto_started {
            state.auto_started = true;
            start(state);
        }
    });
}

pub fn send(action: Action) {
    STATE.with_borrow_mut(|state| match action {
        Action::Start => start(state),
        Action::Stop => {
            if let Status::Running(run) = &state.status {
                run.cancel.store(true, Ordering::Relaxed);
                // Dropping the receiver discards anything still in flight.
                state.status = Status::Stopped;
            }
        }
    });
    repaint_now();
}

fn start(state: &mut State) {
    if matches!(state.status, Status::Running(_)) {
        return;
    }
    let (sender, updates) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    state.status = match speed_test::spawn(Config::cloudflare(), cancel.clone(), sender) {
        Ok(()) => Status::Running(Run {
            updates,
            cancel,
            phase: Phase::Latency,
            fraction: 0.0,
            live: Live::default(),
        }),
        Err(_) => Status::Failed(Failure::Internal),
    };
}

fn repaint_now() {
    // Input arrives between timer ticks, so ask for the repaint directly.
    if let Some(window) = crate::clock::widget_window(INDEX) {
        unsafe { InvalidateRect(window, std::ptr::null(), 0) };
    }
}

/// Applies worker updates. Returns true when the tile needs a repaint.
pub fn poll() -> bool {
    STATE.with_borrow_mut(|state| {
        let mut changed = drain(state);
        let age = age_label(state.saved, now());
        if age != state.age {
            state.age = age;
            changed = true;
        }
        changed
    })
}

fn drain(state: &mut State) -> bool {
    let mut changed = false;
    loop {
        let Status::Running(run) = &mut state.status else {
            return changed;
        };
        let event = match run.updates.try_recv() {
            Ok(event) => event,
            Err(TryRecvError::Empty) => return changed,
            Err(TryRecvError::Disconnected) => Event::Failed(Failure::Internal),
        };
        changed = true;
        match event {
            Event::Progress {
                phase,
                fraction,
                mbps,
            } => {
                run.phase = phase;
                run.fraction = fraction;
                match phase {
                    Phase::Latency => {}
                    Phase::Download => run.live.download = mbps,
                    Phase::Upload => run.live.upload = mbps,
                }
            }
            Event::Latency { latency, jitter } => {
                run.live.latency = Some(latency);
                run.live.jitter = Some(jitter);
            }
            Event::Download(mbps) => run.live.download = Some(mbps),
            Event::Done(result) => {
                let record = Record {
                    result,
                    recorded_at: now(),
                };
                state.saved = Some(record);
                state.status = match write_setting(SETTING, encode(record).as_bytes()) {
                    Ok(()) => Status::Idle,
                    Err(_) => Status::Failed(Failure::Save),
                };
            }
            Event::Failed(failure) => state.status = Status::Failed(failure),
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn encode(record: Record) -> String {
    let Measurement {
        download,
        upload,
        latency,
        jitter,
    } = record.result;
    format!(
        "{download} {upload} {latency} {jitter} {}\n",
        record.recorded_at
    )
}

fn decode(data: &str) -> Option<Record> {
    let fields: Vec<&str> = data.split_whitespace().collect();
    let [download, upload, latency, jitter, recorded_at] = fields.as_slice() else {
        return None;
    };
    let number = |value: &str| {
        value
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 0.0)
    };
    Some(Record {
        result: Measurement {
            download: number(download)?,
            upload: number(upload)?,
            latency: number(latency)?,
            jitter: number(jitter)?,
        },
        recorded_at: recorded_at.parse().ok()?,
    })
}

fn age_label(saved: Option<Record>, now: u64) -> String {
    let Some(record) = saved else {
        return "No result yet".into();
    };
    // A clock moved backwards reads as "just now".
    match now.saturating_sub(record.recorded_at) {
        0..60 => "just now".into(),
        seconds @ 60..3_600 => format!("{}m ago", seconds / 60),
        seconds @ 3_600..86_400 => format!("{}h ago", seconds / 3_600),
        seconds => format!("{}d ago", seconds / 86_400),
    }
}

pub fn action_at_cursor(window: HWND) -> Option<Action> {
    let mut cursor = POINT::default();
    unsafe {
        if GetCursorPos(&mut cursor) == 0 || ScreenToClient(window, &mut cursor) == 0 {
            return None;
        }
    }
    let dpi = unsafe { GetDpiForWindow(window) }.max(96) as i32;
    if !hit_button(cursor, dpi) {
        return None;
    }
    STATE.with_borrow(|state| {
        Some(if matches!(state.status, Status::Running(_)) {
            Action::Stop
        } else {
            Action::Start
        })
    })
}

fn hit_button(point: POINT, dpi: i32) -> bool {
    let [left, top, width, height] = BUTTON.map(|value| value * dpi / 96);
    (left..left + width).contains(&point.x) && (top..top + height).contains(&point.y)
}

pub fn paint(dc: HDC, palette: &Palette, dpi: i32) {
    let s = |value| value * dpi / 96;
    let rect = |x, y, width, height| RECT {
        left: s(x),
        top: s(y),
        right: s(x + width),
        bottom: s(y + height),
    };
    let accent = palette.accent[INDEX];
    rounded_surface(
        dc,
        rect(18, 19, 34, 34),
        s(12),
        palette.sidebar,
        palette.edge,
    );
    draw_widget_icon(dc, INDEX, s(24), s(25), s(22), accent);
    draw_display(dc, s(62), s(18), s(20), palette.text, "Speed test");

    STATE.with_borrow(|state| {
        draw_text(dc, s(63), s(42), s(11), palette.muted, &state.age);

        let live = match &state.status {
            Status::Running(run) => run.live,
            _ => Live::default(),
        };
        let saved = state.saved.map(|record| record.result);
        let columns = [
            (
                "Download",
                "Mbps",
                live.download,
                saved.map(|r| r.download),
                1,
            ),
            ("Upload", "Mbps", live.upload, saved.map(|r| r.upload), 1),
            ("Latency", "ms", live.latency, saved.map(|r| r.latency), 0),
            ("Jitter", "ms", live.jitter, saved.map(|r| r.jitter), 0),
        ];
        let alignment = unsafe { SetTextAlign(dc, TA_CENTER) };
        for (index, (label, unit, current, previous, decimals)) in columns.into_iter().enumerate() {
            let center = s(59 + index as i32 * 82);
            // Saved values are dimmed while a newer run is pending or has ended early.
            let fresh = current.is_some() || matches!(state.status, Status::Idle);
            let value = current
                .or(previous)
                .map_or_else(|| "—".into(), |value| format!("{value:.decimals$}"));
            let color = if fresh { palette.text } else { palette.muted };
            draw_text(dc, center, s(62), s(11), palette.muted, label);
            draw_display(dc, center, s(78), s(23), color, &value);
            draw_text(dc, center, s(108), s(11), palette.muted, unit);
        }
        unsafe { SetTextAlign(dc, alignment) };

        let (message, button) = match &state.status {
            Status::Idle => (String::new(), "Start"),
            Status::Stopped => ("Stopped".into(), "Start"),
            Status::Failed(failure) => (failure.to_string(), "Retry"),
            Status::Running(run) => {
                let message = match run.phase {
                    Phase::Latency => "Measuring latency…".into(),
                    Phase::Download => progress_text("Downloading", run.live.download),
                    Phase::Upload => progress_text("Uploading", run.live.upload),
                };
                (message, "Stop")
            }
        };
        let saved_dc = unsafe { SaveDC(dc) };
        if saved_dc != 0 {
            unsafe { IntersectClipRect(dc, s(18), s(130), s(258), s(166)) };
            draw_text(dc, s(18), s(137), s(12), palette.text, &message);
            unsafe { RestoreDC(dc, saved_dc) };
        }
        if let Status::Running(run) = &state.status {
            rounded_surface(dc, rect(18, 156, 236, 5), s(5), palette.edge, palette.edge);
            let filled = (236.0 * overall(run.phase, run.fraction)).round() as i32;
            if filled > 0 {
                rounded_surface(dc, rect(18, 156, filled.max(5), 5), s(5), accent, accent);
            }
        }

        let [left, top, width, height] = BUTTON;
        rounded_surface(
            dc,
            rect(left, top, width, height),
            s(14),
            palette.sidebar,
            accent,
        );
        let alignment = unsafe { SetTextAlign(dc, TA_CENTER) };
        draw_display(
            dc,
            s(left + width / 2),
            s(top + 7),
            s(13),
            palette.text,
            button,
        );
        unsafe { SetTextAlign(dc, alignment) };
    });
}

fn progress_text(verb: &str, mbps: Option<f64>) -> String {
    match mbps {
        Some(mbps) => format!("{verb}… {mbps:.1} Mbps"),
        None => format!("{verb}…"),
    }
}

/// Position of the whole run on the progress bar, from 0 to 1.
fn overall(phase: Phase, fraction: f64) -> f64 {
    let (start, share) = match phase {
        Phase::Latency => (0.0, 0.1),
        Phase::Download => (0.1, 0.45),
        Phase::Upload => (0.55, 0.45),
    };
    start + share * fraction.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(recorded_at: u64) -> Record {
        Record {
            result: Measurement {
                download: 93.25,
                upload: 11.5,
                latency: 24.0,
                jitter: 3.5,
            },
            recorded_at,
        }
    }

    #[test]
    fn saved_result_round_trips_and_rejects_damage() {
        let saved = record(1_700_000_000);
        assert_eq!(decode(&encode(saved)), Some(saved));
        for bad in [
            "",
            "1 2 3 4",
            "1 2 3 4 5 6",
            "NaN 2 3 4 5",
            "-1 2 3 4 5",
            "a b c d e",
        ] {
            assert_eq!(decode(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn formats_result_age() {
        let saved = Some(record(1_000_000));
        for (elapsed, label) in [
            (0, "just now"),
            (59, "just now"),
            (60, "1m ago"),
            (3_599, "59m ago"),
            (3_600, "1h ago"),
            (86_399, "23h ago"),
            (86_400, "1d ago"),
            (3 * 86_400, "3d ago"),
        ] {
            assert_eq!(age_label(saved, 1_000_000 + elapsed), label);
        }
        assert_eq!(age_label(saved, 5), "just now");
        assert_eq!(age_label(None, 5), "No result yet");
    }

    #[test]
    fn button_hit_area_follows_dpi() {
        let at = |x, y| POINT { x, y };
        assert!(hit_button(at(266, 132), 96));
        assert!(!hit_button(at(346, 132), 96));
        assert!(hit_button(at(532, 264), 192));
        assert!(!hit_button(at(266, 132), 192));
    }

    fn running() -> (mpsc::Sender<Event>, State) {
        let (sender, updates) = mpsc::channel();
        let state = State {
            status: Status::Running(Run {
                updates,
                cancel: Arc::new(AtomicBool::new(false)),
                phase: Phase::Latency,
                fraction: 0.0,
                live: Live::default(),
            }),
            saved: Some(record(10)),
            loaded: true,
            auto_started: true,
            age: String::new(),
        };
        (sender, state)
    }

    #[test]
    fn failed_run_keeps_the_saved_result() {
        let (sender, mut state) = running();
        sender.send(Event::Download(500.0)).unwrap();
        sender.send(Event::Failed(Failure::Status(429))).unwrap();
        assert!(drain(&mut state));
        assert!(matches!(state.status, Status::Failed(Failure::Status(429))));
        assert_eq!(state.saved, Some(record(10)));
    }

    #[test]
    fn lost_worker_is_reported_as_a_failure() {
        let (sender, mut state) = running();
        drop(sender);
        assert!(drain(&mut state));
        assert!(matches!(state.status, Status::Failed(Failure::Internal)));
    }
}
