#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod appearance;
#[cfg(windows)]
mod backdrop;
#[cfg(windows)]
mod clock;
#[cfg(windows)]
mod glass;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod layout_preview;
#[cfg(windows)]
mod manager;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod media_tile;
#[cfg(windows)]
mod shortcut;
#[cfg(windows)]
mod speed_test;
#[cfg(windows)]
mod speed_tile;
#[cfg(windows)]
mod system_tile;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod world_clock;

#[cfg(windows)]
fn main() {
    if let Err(error) = clock::run() {
        clock::report_error(&error);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("DeskTiles requires Windows.");
    std::process::exit(1);
}
