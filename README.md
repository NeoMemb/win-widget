# DeskTiles

DeskTiles is a Windows desktop widget project. The native host runs the Lagos clock, Toronto clock, and Lagos date in the signed-in Windows session. They start in the top-right corner of the primary display. Launching DeskTiles opens a resizable native manager with a card for each widget. **Close** leaves the widgets running. Reopen the manager by launching DeskTiles again or choosing **Open DeskTiles** from a widget’s right-click menu. **Exit DeskTiles** closes the manager and widgets. Visibility is saved for the next launch. Hover over a tile and click the lock in its top-right corner to unlock the layout, then drag the tile. Click the lock again to keep the layout in place. The manager and the widget’s right-click menu also control the layout lock. Positions and the lock setting are saved across launches.

In the manager’s **Settings**, select **Light** or **Dark** and choose a widget transparency preset. **Solid** gives maximum contrast, while **Glass** and **More transparent** let progressively more wallpaper show through. The theme and transparency are saved across launches.

## Layout and clock settings

Open **Layout** in the manager to preview visible tiles across your desktop. Unlock the layout, then drag a tile in the preview to move it on your desktop. Lock it again to prevent accidental movement. The two clock buttons on this page let you select a city for each clock. The date widget remains on Lagos time.

For a portable copy, put the executable in a permanent folder before choosing **Settings → Create Start menu shortcut**. Open **DeskTiles (Portable)** from Start to relaunch it. If you move the executable, create the shortcut again from the new location.

## Now Playing

In **Desktop**, choose **Show Now Playing**, then start music in an app that exposes a Windows media session. DeskTiles uses the current session’s track, artist, artwork, and playback controls. Available actions depend on the player.

## System

The System card shows CPU utilization, physical memory usage, and occupied space on the Windows system drive. It samples once per second while enabled. The System and Now Playing cards are 364 × 176 logical pixels, the width of two square tiles plus the gap. Enable or hide them in Desktop and drag them with the layout unlocked.

## Download and build

The Windows x64 release ZIP contains a portable executable. Keep it in a permanent folder and create a shortcut there if you want to launch it again easily. A signed setup package installs DeskTiles per user and adds it to the Windows Start menu when available.

1. Open [GitHub Releases](https://github.com/abuAbdur-rahman/win-widget/releases) and download **DeskTiles-Windows-x64.zip** from the desired prerelease.
2. If an older copy is running, right-click a widget and choose **Exit DeskTiles**.
3. Extract the ZIP and run its `desktiles.exe` on x64 Windows. The manager opens on launch.

To build locally on Windows, install stable Rust and the MSVC C++ Build Tools with a Windows SDK, then run `cargo build --locked --release`. The executable is `target/release/desktiles.exe`.

## Windows 11 validation

On a Windows 11 24H2 machine with a precision touchpad, launch the clock and cover it with an ordinary application. Test the three-finger Show Desktop gesture, Win+D, and the taskbar Show Desktop button. For each, check that the clock appears and the restored application covers it again. Restart Windows Explorer from Task Manager and check that the clock returns. Also check the right-click exit menu, display scaling, and sleep and resume. Record the Windows build and any flicker. CI compiles the executable. These desktop checks require an interactive Windows session.

## Browser previews and planned components

Serve this folder from a local static server and open `index.html` for the manager or `desktop.html` for the desktop simulation. The previews share visibility settings, show live clocks and the Lagos date, and simulate media controls and Show Desktop.

The local MCP server and native background blur remain planned. The current manager uses Win32, and widget transparency uses a tint. See [RESEARCH.md](RESEARCH.md) for the architecture and shell research.


## Installer and signed updates

The per-user NSIS installer asks any running DeskTiles host to exit, waits for it to stop, installs into `%LOCALAPPDATA%\Programs\DeskTiles`, and opens the manager. It creates a Start menu shortcut and keeps the existing widget layout and visibility settings. In the manager, **Check for updates** shows the current version and update status. **Install update** downloads and verifies the installer before launch. Newer portable-only releases show **Open release page** so you can download the ZIP from GitHub.

CI checks the Windows executable and installer builds. Signed releases are prepared on a Windows signing machine with the Windows SDK, NSIS, Minisign, and the project’s code-signing certificate. Keep the signing keys outside the checkout.

```powershell
.\scripts\Build-SignedRelease.ps1 -CertificateThumbprint <thumbprint> -TimestampUrl <RFC3161-URL> -UpdatePublicKey <public-key-file> -UpdatePrivateKey <private-key-file>
```

The script embeds the Minisign public key, signs and timestamps the app before packaging, then signs and verifies the installer. It signs the final installer with Minisign and verifies that signature against the same public key. The verified release files go under `target/signed/v<version>`. Attach the installer and its `.minisig` file to the matching GitHub release after validation. Authenticode identifies the publisher to Windows. Minisign authenticates the update payload to DeskTiles.

### Alpha 3 test installer

Microsoft Defender reported a Trojan detection against the unsigned Alpha 3 setup artifact from Windows build `46515730766`. The detection name and cause remain unconfirmed. Keep the flagged installer unopened. The setup executable’s SHA-256 is `865f3f45234c91e520e220a4e36901fce766b8a6f93856dc869af7b8876a1713` for [Microsoft file analysis](https://www.microsoft.com/en-us/wdsi/filesubmission). A valid signature identifies the publisher and preserves integrity. Defender still evaluates the file independently.
