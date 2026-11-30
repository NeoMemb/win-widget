# DeskTiles

DeskTiles is a Windows desktop widget project. The native host runs the Lagos clock, Toronto clock, and Lagos date in the signed-in Windows session. They start in the top-right corner of the primary display. Launching DeskTiles opens a native manager with visibility checkboxes. **Close** leaves the widgets running. Reopen the manager by launching DeskTiles again or choosing **Open DeskTiles** from a widget’s right-click menu. **Exit DeskTiles** closes the manager and widgets. Visibility is saved for the next launch. Hover over a tile and click the lock in its top-right corner to unlock the layout, then drag the tile. Click the lock again to keep the layout in place. The manager checkbox and the widget’s right-click menu also control the layout lock. Positions and the lock setting are saved across launches.

In the manager’s **Settings**, select **Light** or **Dark** and choose a widget transparency preset. **Solid** gives maximum contrast, while **Glass** and **More transparent** let progressively more wallpaper show through. The theme and transparency are saved across launches.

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


## Installer and signed updates

The per-user NSIS installer asks any running DeskTiles host to exit, waits for it to stop, installs into `%LOCALAPPDATA%\Programs\DeskTiles`, and opens the manager. It creates a Start menu shortcut and keeps the existing widget layout and visibility settings. In the manager, **Check for updates** shows the current version and update status. **Install update** downloads and verifies the installer before launch.

For a signed release, set the GitHub repository variable `DESKTILES_UPDATE_PUBLIC_KEY` to the base64 line from the project's Minisign public key, then build with the Windows workflow. Keep the private key outside the repository. Authenticode-sign and timestamp the installer using the project's Windows code-signing certificate, then create the detached Minisign signature over that final installer:

```powershell
signtool sign /sha1 <certificate-thumbprint> /fd SHA256 /tr <timestamp-url> /td SHA256 DeskTiles-Windows-x64-Setup.exe
minisign -S -s <private-key-path> -m DeskTiles-Windows-x64-Setup.exe -t "DeskTiles 0.0.1-alpha.3"
```

Attach the installer and `DeskTiles-Windows-x64-Setup.exe.minisig` to the matching `v0.0.1-alpha.3` GitHub release. For future versions, update both the tag and the trusted comment. Authenticode identifies the publisher to Windows. The separate Minisign signature is what DeskTiles verifies before running an update. Builds without a configured public key can check for updates and cannot launch an update installer.
