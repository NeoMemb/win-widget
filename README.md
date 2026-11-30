# DeskTiles

DeskTiles is a Windows desktop widget project. The native host runs the Lagos clock, Toronto clock, and Lagos date in the signed-in Windows session. They start in the top-right corner of the primary display. Launching DeskTiles opens a native manager with visibility checkboxes. **Close** leaves the widgets running. Reopen the manager by launching DeskTiles again or choosing **Open DeskTiles** from a widget’s right-click menu. **Exit DeskTiles** closes the manager and widgets. Visibility is saved for the next launch. Clear **Lock widget layout** in the manager or choose **Unlock layout** from a widget’s right-click menu. Drag a tile to move it, then lock the layout to keep it in place. Positions and the lock setting are saved across launches.

## Download and build

1. Open [GitHub Releases](https://github.com/abuAbdur-rahman/win-widget/releases) and download **DeskTiles-Windows-x64.zip** from the desired prerelease.
2. If an older copy is running, right-click a widget and choose **Exit DeskTiles**.
3. Extract the ZIP and run its `desktiles.exe` on x64 Windows. The manager opens on launch.

To build locally on Windows, install stable Rust and the MSVC C++ Build Tools with a Windows SDK, then run `cargo build --locked --release`. The executable is `target/release/desktiles.exe`.

## Windows 11 validation

On a Windows 11 24H2 machine with a precision touchpad, launch the clock and cover it with an ordinary application. Test the three-finger Show Desktop gesture, Win+D, and the taskbar Show Desktop button. For each, check that the clock appears and the restored application covers it again. Restart Windows Explorer from Task Manager and check that the clock returns. Also check the right-click exit menu, display scaling, and sleep and resume. Record the Windows build and any flicker. CI compiles the executable. These desktop checks require an interactive Windows session.

## Browser previews and planned components

Serve this folder from a local static server and open `index.html` for the manager or `desktop.html` for the desktop simulation. The previews share visibility settings, show live clocks and the Lagos date, and simulate media controls and Show Desktop.

The Tauri manager, local MCP server, and native Now Playing widget are planned. See [RESEARCH.md](RESEARCH.md) for the architecture and shell research.
