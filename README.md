# DeskTiles

Native desktop widgets for Windows. Arrange world clocks, a Lagos date tile, Now Playing, system gauges, and a live Internet speed test in a resizable manager, then leave the tiles on your desktop. The Glass appearance renders each tile as liquid glass that bends and blurs your wallpaper.

**Actual author:** <https://github.com/abuAbdur-rahman/win-widget/> (the original DeskTiles project and author)

**Download the EXE:** <https://github.com/neomemb/win-widget/releases>

[Download the Windows beta][latest release] · [Speed test validation](TEST.md) · [Report a bug][issues] · [Contribute](CONTRIBUTING.md) · [Security](SECURITY.md)

![DeskTiles design preview showing Lagos and Toronto clocks alongside circular CPU, RAM, and disk gauges DeskTiles design showing the internet speed test](image_1.bmp)

*Illustration of the clock, Internet speed and System tiles using sample readings.*

## Features

| Widget or control | What it does |
| --- | --- |
| World clocks | Two configurable city clocks with hour and minute displays. Defaults are Lagos and Toronto. |
| Lagos date | Local date and weekday for Lagos. |
| Now Playing | Artwork, track details, and supported playback controls from the current Windows media session. Enable it in **Desktop**. |
| System | Circular gauges for CPU, physical memory, and system disk usage. |
| Speed test | Live download, upload, latency, and jitter check against Cloudflare, with Start, Stop, and Retry. Enable it in **Desktop**. It tests once per app session when first shown and keeps the last completed result. A run can use a lot of data: about 125 MB in each direction at 100 Mbps. |
| Layout | Preview visible widgets, unlock the layout, and drag them into place. Visibility, positions, and clock cities are saved. |
| Appearance | Light, dark and liquid-glass themes with three widget transparency presets. |
| Updates | Discover newer releases and open the release page for portable builds. In-app installation requires signed update assets and a build that includes the verification key. |

## Speed test widget

![DeskTiles Speed test widget showing Download 18.8 Mbps, Upload 13.7 Mbps, Latency 198 ms, Jitter 25 ms, and a last-tested time](docs/images/speed-test-tile.png)
![Liquid glass theme](image.png)

The Speed test widget measures download and upload throughput in Mbps along with latency and jitter in milliseconds using Cloudflare's public speed-test endpoints. It is hidden by default.

- To enable it, open **Desktop** in the manager and switch on **Internet speed test**.
- The first time it becomes visible in an app session, it runs automatically. After that, use **Start** to test again or **Stop** to cancel a running test.
- Only a fully completed test updates the saved readings and timestamp. Stopping or failing retains the previous completed result and time-ago label.
- The widget needs HTTPS access to `speed.cloudflare.com`. The [speed test validation report](TEST.md) compares a DeskTiles run with fast.com (18.8 Mbps measured by DeskTiles versus 19 Mbps shown by fast.com, the same value rounded to a whole number) and documents the methodology and limitations.

## Install and run

### Install the portable beta

The public beta is an unsigned, portable 64-bit Windows ZIP. It does not need an installer.

1. Download **DeskTiles-Windows-x64.zip** from the [neomemb/win-widget Releases page][releases].
2. If DeskTiles is already running, right-click a desktop widget and choose **Exit DeskTiles**. Only one copy can run per Windows session.
3. Extract the ZIP to a permanent folder, such as `%USERPROFILE%\Apps\DeskTiles`. Do not run it from inside the ZIP or from a temporary downloads folder.
4. Start `desktiles.exe` from that folder. The manager opens alongside the desktop widgets.
5. Optional: in DeskTiles, open **Settings → Create Start menu shortcut** to add **DeskTiles (Portable)** to Windows Start. Keep `desktiles.exe` in the same folder so the shortcut keeps working.

Windows may show a Microsoft Defender SmartScreen warning because the beta is unsigned. Download only from the [neomemb/win-widget Releases page][releases]; to compare the EXE with the published build, see [verify the portable release](docs/installing-and-signing.md#portable-release). The portable build runs from the extracted folder, and its Start menu shortcut points to that folder.

### Run and manage DeskTiles

- **First run:** The manager and default widgets appear. Use the **Desktop** page to show or hide individual widgets, **Layout** to reposition them, and **Appearance** to choose a theme and transparency. Speed test is off by default.
- **Close versus Exit:** **Close** hides only the manager and leaves the widgets running. **Exit DeskTiles** in a widget's right-click menu closes the app and all widgets. To reopen the manager, launch `desktiles.exe` again or choose **Open DeskTiles** from a widget's context menu. Launching DeskTiles while it is already running brings back its manager instead of starting a second copy.
- **Saved settings:** Widget visibility, layout, clock cities, appearance, and the last completed speed-test result are stored in `%LOCALAPPDATA%\DeskTiles`. They persist across restarts and when you exit DeskTiles and replace the EXE with a newer portable build.
- **Updating:** Exit DeskTiles, replace the extracted `desktiles.exe` with the newer release's EXE, and launch it again. Settings in `%LOCALAPPDATA%\DeskTiles` are preserved.
- **Removing the portable app:** Choose **Exit DeskTiles**, delete the extracted folder, and remove the **DeskTiles (Portable)** Start menu shortcut if you created one. Delete `%LOCALAPPDATA%\DeskTiles` as well only if you also want to clear saved settings.
- **Installer:** A per-user NSIS setup package exists for local testing and installs under `%LOCALAPPDATA%\Programs\DeskTiles`, but a public signed setup is still pending. See [build a test installer](docs/installing-and-signing.md#build-a-test-installer-on-windows).

### Build from source

On 64-bit Windows, install stable Rust with the MSVC toolchain, the MSVC C++ Build Tools, and a Windows SDK. From the repository root:

```powershell
cargo build --locked --release
.\target\release\desktiles.exe
```

See [contributing](CONTRIBUTING.md) for formatting, lint, and test commands, and [installing and signing](docs/installing-and-signing.md) for the installer and updater workflow.

### Troubleshooting

- **A launch says DeskTiles is already running.** Exit the existing copy from a widget's right-click menu (**Exit DeskTiles**), then launch the new copy.
- **Windows warns about the downloaded EXE.** The portable beta is unsigned. Confirm that it came from the [neomemb/win-widget Releases page][releases] and, if you want to verify it, compare its SHA256 hash using the [portable release verification steps](docs/installing-and-signing.md#portable-release). Keep Defender enabled and leave any blocked file blocked while you investigate it.
- **The speed test times out or reports no connection.** Confirm that the PC can reach `https://speed.cloudflare.com` and click **Retry**. A stopped or failed run keeps the last completed readings.

## Stack

| Layer | Technology |
| --- | --- |
| Desktop manager and widgets | [Rust](https://www.rust-lang.org/), [Win32](https://learn.microsoft.com/en-us/windows/win32/), GDI and DWM |
| Windows bindings | [windows-rs](https://github.com/microsoft/windows-rs) and `windows-sys` |
| Media and time | Windows Global System Media Transport Controls, `chrono`, and `chrono-tz` |
| Speed test | Cloudflare `speed.cloudflare.com` download and upload endpoints over HTTPS |
| Setup and updates | [NSIS](https://nsis.sourceforge.io/), Authenticode, and [Minisign](https://jedisct1.github.io/minisign/) |
| Build and distribution | GitHub Actions and GitHub Releases |
| Design prototypes | Standalone HTML, CSS, and JavaScript |

The current app is native Win32. [Architecture and Windows shell research](RESEARCH.md)

<details>
<summary>Layout preview and browser prototypes</summary>

![DeskTiles layout illustration with five desktop widgets and time zone controls](docs/images/layout-preview.png)

*Illustration of the Layout page.*

Serve the repository root with a local static server to try [the early manager prototype](index.html) and [desktop simulation](desktop.html). Media controls and Show Desktop are simulated in these pages.

</details>

## Beta status

Hands-on Windows validation is still needed for mixed-DPI dragging, Show Desktop, Explorer restart recovery, and live media controls. Public signed setup, background blur, and local MCP controls remain pending.

## License

The source is publicly visible. The project has not yet selected an open-source license.

DeskTiles was created by the author of [abuAbdur-rahman/win-widget](https://github.com/abuAbdur-rahman/win-widget/). Download published Windows executables from [neomemb/win-widget Releases](https://github.com/neomemb/win-widget/releases).

[releases]: https://github.com/neomemb/win-widget/releases
[issues]: https://github.com/abuAbdur-rahman/win-widget/issues
[latest release]: https://github.com/neomemb/win-widget/releases
