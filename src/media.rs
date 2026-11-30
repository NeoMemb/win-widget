use std::cell::RefCell;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use windows::Graphics::Imaging::*;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

pub const INDEX: usize = 3;
pub const ART_SIZE: u32 = 64;

#[derive(Clone, Copy)]
pub enum Action {
    Previous,
    Toggle,
    Next,
}

impl Action {
    pub const ALL: [Self; 3] = [Self::Previous, Self::Toggle, Self::Next];
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Track {
    source: String,
    pub title: String,
    pub artist: String,
    pub art: Option<Vec<u8>>,
    pub playing: bool,
    pub enabled: [bool; 3],
}

struct Client {
    commands: Sender<Action>,
    updates: Receiver<Track>,
    current: Track,
}

thread_local! {
    static CLIENT: RefCell<Option<Client>> = const { RefCell::new(None) };
}

pub fn set_visible(visible: bool) {
    if !visible {
        CLIENT.replace(None);
    } else if CLIENT.with(|slot| slot.borrow().is_none()) {
        start();
    }
}

fn start() {
    let (commands, command_rx) = mpsc::channel();
    let (update_tx, updates) = mpsc::channel();
    if std::thread::Builder::new()
        .name("DeskTiles media".into())
        .spawn(move || worker(command_rx, update_tx))
        .is_ok()
    {
        CLIENT.replace(Some(Client {
            commands,
            updates,
            current: Track::default(),
        }));
    }
}

pub fn with_track<T>(read: impl FnOnce(&Track) -> T) -> T {
    CLIENT.with(|client| match client.borrow().as_ref() {
        Some(client) => read(&client.current),
        None => read(&Track::default()),
    })
}

pub fn poll() -> bool {
    CLIENT.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(client) = slot.as_mut() else {
            return false;
        };
        let Some(next) = client.updates.try_iter().last() else {
            return false;
        };
        client.current = next;
        true
    })
}

pub fn send(action: Action) {
    CLIENT.with(|slot| {
        if let Some(client) = slot.borrow().as_ref() {
            let _ = client.commands.send(action);
        }
    });
}

fn worker(commands: Receiver<Action>, updates: Sender<Track>) {
    if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok() {
        run_session_loop(commands, updates);
        unsafe { RoUninitialize() };
    }
}

fn run_session_loop(commands: Receiver<Action>, updates: Sender<Track>) {
    let mut manager = None;
    let mut previous = Track::default();
    loop {
        if manager.is_none() {
            manager = Manager::RequestAsync()
                .and_then(|request| request.join())
                .ok();
        }
        let session = manager
            .as_ref()
            .and_then(|value| value.GetCurrentSession().ok());
        let track = session
            .as_ref()
            .map(|session| read_track(session, &previous))
            .unwrap_or_default();
        if track != previous {
            if updates.send(track.clone()).is_err() {
                return;
            }
            previous = track;
        }

        match commands.recv_timeout(Duration::from_secs(1)) {
            Ok(action) => {
                if let Some(session) = session.as_ref() {
                    let result = match action {
                        Action::Previous => session.TrySkipPreviousAsync(),
                        Action::Toggle => {
                            let controls =
                                session.GetPlaybackInfo().and_then(|info| info.Controls());
                            if controls.is_ok_and(|value| {
                                value.IsPlayPauseToggleEnabled().unwrap_or(false)
                            }) {
                                session.TryTogglePlayPauseAsync()
                            } else if previous.playing {
                                session.TryPauseAsync()
                            } else {
                                session.TryPlayAsync()
                            }
                        }
                        Action::Next => session.TrySkipNextAsync(),
                    };
                    let _ = result.and_then(|operation| operation.join());
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn read_track(session: &Session, previous: &Track) -> Track {
    let source = session
        .SourceAppUserModelId()
        .map(|value| value.to_string())
        .unwrap_or_default();
    let properties = session
        .TryGetMediaPropertiesAsync()
        .and_then(|request| request.join())
        .ok();
    let mut track = Track {
        source,
        ..Track::default()
    };
    if let Some(properties) = properties {
        track.title = properties
            .Title()
            .map(|value| value.to_string())
            .unwrap_or_default();
        track.artist = properties
            .Artist()
            .map(|value| value.to_string())
            .unwrap_or_default();
        track.art = if track.source == previous.source
            && track.title == previous.title
            && track.artist == previous.artist
        {
            previous.art.clone()
        } else {
            artwork(&properties).ok()
        };
    }
    if let Ok(info) = session.GetPlaybackInfo() {
        track.playing = info
            .PlaybackStatus()
            .is_ok_and(|status| status == Playback::Playing);
        if let Ok(controls) = info.Controls() {
            track.enabled = [
                controls.IsPreviousEnabled().unwrap_or(false),
                controls.IsPlayPauseToggleEnabled().unwrap_or(false)
                    || if track.playing {
                        controls.IsPauseEnabled().unwrap_or(false)
                    } else {
                        controls.IsPlayEnabled().unwrap_or(false)
                    },
                controls.IsNextEnabled().unwrap_or(false),
            ];
        }
    }
    track
}

fn artwork(properties: &Properties) -> windows::core::Result<Vec<u8>> {
    let stream = properties.Thumbnail()?.OpenReadAsync()?.join()?;
    if stream.Size()? > 8 * 1024 * 1024 {
        return Ok(Vec::new());
    }
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    if u64::from(decoder.PixelWidth()?) * u64::from(decoder.PixelHeight()?) > 16_000_000 {
        return Ok(Vec::new());
    }
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(ART_SIZE)?;
    transform.SetScaledHeight(ART_SIZE)?;
    let bytes = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    Ok(bytes.as_slice().to_vec())
}
