# DeskTiles

Native desktop widgets for Windows. Arrange world clocks, a Lagos date tile, Now Playing, system gauges, and a live Internet speed test in a resizable manager, then leave the tiles on your desktop. The Glass appearance renders each tile as liquid glass that bends and blurs your wallpaper.

**Actual author:** <https://github.com/abuAbdur-rahman/win-widget/> (the original DeskTiles project and author)

**Download the EXE:** <https://github.com/neomemb/win-widget/releases>

[Download the Windows beta][latest release] · [Demo](#demo) · [Speed test](#speed-test-widget) · [Liquid glass](#liquid-glass) · [Speed test validation](TEST.md) · [Report a bug][issues] · [Contribute](CONTRIBUTING.md) · [Security](SECURITY.md)

![DeskTiles Speed test widget showing Download 18.8 Mbps, Upload 13.7 Mbps, Latency 198 ms, Jitter 25 ms, and a last-tested time](image_2.bmp)

*Illustration of the clock, Internet speed and System tiles using sample readings.*

## Demo

<video controls muted loop playsinline preload="metadata" poster="docs/images/layout-preview.png" width="100%">
  <source src="docs/images/desktiles-demo.mp4" type="video/mp4">
  Your browser cannot play this video. <a href="docs/images/desktiles-demo.mp4">Download the DeskTiles demo video</a>.
</video>

*Watch DeskTiles in action: liquid glass desktop widgets and the Layout page. If your viewer does not play the video, open [desktiles-demo.mp4](docs/images/desktiles-demo.mp4) or see the [layout preview still](docs/images/layout-preview.png).*

## Features

| Widget or control | What it does |
| --- | --- |
| World clocks | Two configurable city clocks with hour and minute displays. Defaults are Lagos and Toronto. |
| Lagos date | Local date and weekday for Lagos. |
| Now Playing | Artwork, track details, and supported playback controls from the current Windows media session. Enable it in **Desktop**. |
| System | Circular gauges for CPU, physical memory, and system disk usage. |
| Speed test | Live download, upload, latency, and jitter check against Cloudflare, with Start, Stop, and Retry. Enable it in **Desktop**. It tests once per app session when first shown and keeps the last completed result. A run can use a lot of data: about 125 MB in each direction at 100 Mbps. |
| Layout | Preview visible widgets, unlock the layout, and drag them into place. Visibility, positions, and clock cities are saved. |
| Appearance | Light and dark themes with three styles: Opaque, [Glass](#liquid-glass) (liquid glass, the default) and Clear. |
| Updates | Discover newer releases and open the release page for portable builds. In-app installation requires signed update assets and a build that includes the verification key. |

## Speed test widget

![DeskTiles Speed test widget showing Download 18.8 Mbps, Upload 13.7 Mbps, Latency 198 ms, Jitter 25 ms, and a last-tested time](docs/images/speed-test-tile.png)

The Speed test widget measures download and upload throughput in Mbps along with latency and jitter in milliseconds using Cloudflare's public speed-test endpoints. It is hidden by default.

### Using it

1. Open **Desktop** in the manager and switch on **Internet speed test**.
2. The first time the tile becomes visible in an app session, a test runs automatically.
3. After that, select **Start** to test again, **Stop** to cancel, or **Retry** after a failure.

While a test runs, the tile shows the current stage, live Mbps and a progress bar. Hiding the tile does not cancel a running test. Under the title, a label such as *just now*, *5m ago* or *2h ago* shows the age of the saved result.

### How it measures

Stages run in this order:

| Stage | Method |
| --- | --- |
| Latency and jitter | One request to open the connection, then 12 timed empty requests. Latency is the median. Jitter is the average change between consecutive samples. |
| Download | 6 parallel streams, each requesting 5 MB at a time. A 2-second warm-up is followed by an 8-second measurement window. |
| Upload | The same streams and timing, sending 5 MB request bodies. |

### Results and data use

- Only a fully completed test replaces the saved readings. They are stored in `%LOCALAPPDATA%\DeskTiles` and survive restarts.
- After a stopped or failed test, earlier values appear dimmed until new ones arrive.
- **Data use:** a test can use a lot of data, about 125 MB in each direction at 100 Mbps, and more on faster links. Bear this in mind on a metered or mobile connection, especially as the first display of the tile in a session starts a test.
- The tile needs HTTPS access to `speed.cloudflare.com`.

The [speed test validation report](TEST.md) compares a DeskTiles run with fast.com (18.8 Mbps measured by DeskTiles versus 19 Mbps shown by fast.com) and documents the methodology and limitations. Results vary with the server, network load and time of day.

### Error codes

| Code | Meaning |
| --- | --- |
| `NET_TIMEOUT` | No data arrived in time. |
| `NET_DNS` | The server name could not be resolved. |
| `NET_CONNECT` | A connection could not be made. |
| `NET_TLS` | The secure connection failed. |
| `NET_IO` | The connection was lost. |
| `HTTP_429`, `HTTP_5xx` | Cloudflare is busy or returned an error. Try again later. |
| Other `HTTP_` codes | The request was refused. |
| `SAVE_ERR` | The result could not be saved. |
| `APP_ERR` | The test ended unexpectedly. |

## Liquid glass

The **Glass** style draws each tile as a curved pane over your wallpaper. It is a native Rust adaptation of the core shader from [ybouane/liquidglass](https://github.com/ybouane/liquidglass), running on the CPU and drawn with GDI. It uses no browser, WebView or WebGL.

It is the default style. To select it, open **Appearance** and choose **Glass**. Choose **Opaque** or **Clear** to turn it off. Until the wallpaper has loaded, tiles use the classic gradient style.

### Effects

| Setting in `src/glass.rs` | Default | Effect |
| --- | --- | --- |
| `radius` | 40 px | Corner radius |
| `z_radius` | 40 px | Depth of the curved bevel |
| `refraction` | 1.8 | How strongly the glass bends the wallpaper |
| `chroma` | 0.35 | Colour fringing near the edges |
| `edge_highlight` | 0.05 | Rim lighting |
| `specular` | 0 | Glossy highlights |
| `fresnel` | 1.0 | Reflection at grazing angles |
| `brightness` | 0 | From -0.5 to 0.5 |
| `saturation` | 0 | From -1 to 1 |
| `tint` | 0 | Cool colour cast |
| `blur_px` | 3 | Background blur radius |

Pixel values are for 100% scaling and grow with display scaling. These settings are compile-time only: edit `Glass::default()` and rebuild. If you change `radius`, also update the window corner diameter (twice the radius) in `round_window` in `src/clock.rs`.

A theme colour is mixed over the glass for readability: 8% in dark mode and 45% in light mode (`src/backdrop.rs`).

### How it works

1. `src/backdrop.rs` reads each monitor's wallpaper and applies the Windows fit mode (Fill, Fit, Stretch, Tile, Center or Span).
2. It crops the area behind a tile, plus a margin so the glass can bend its surroundings.
3. `src/glass.rs` calculates refraction, blur and lighting.
4. While you drag a tile, it rises above other windows and redraws from the live screen about 30 times a second, so it refracts apps, icons and video. It returns to the desktop level when released. At 150% scaling and above, live frames are rendered at half resolution. This needs Windows 10 version 2004 or later, and the dragged tile does not appear in screenshots.

At rest, each tile's image is cached and rebuilt when the tile's position or size, the theme or the wallpaper changes.

Desktop icons are captured from the desktop window with `PrintWindow` and laid over the wallpaper, so a tile dropped on an icon refracts it. The app checks the wallpaper and icons about once a second. All images are processed locally and are not saved.

### Performance and memory

Rendering uses CPU time when a tile image is rebuilt, and the desktop is captured about once a second. Each monitor's wallpaper is also held in memory in several copies at 4 bytes per pixel: each copy is about 8 MB at 1080p and 33 MB at 4K, and up to about four exist at once. It stays loaded even when another style is selected. Very large wallpapers in Center or Tile mode are not yet size-limited.

### Limitations

- Only the wallpaper and desktop icons are refracted. A resting tile stays behind app windows; live refraction of apps applies only while dragging.
- Corner edges are clipped without anti-aliasing and may look slightly jagged.
- Drop shadow, noise distortion, dome mode and button press effects from the original library are not included.
- Icon boxes, buttons and the album art placeholder remain solid.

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

- **First run:** The manager and default widgets appear. Use the **Desktop** page to show or hide individual widgets, **Layout** to reposition them, and **Appearance** to choose a theme and style. Speed test is off by default.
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
- **The glass does not line up with the wallpaper.** Note your wallpaper fit mode and display scaling, then [report it][issues] with a screenshot. Choose **Opaque** or **Clear** in the meantime.
- **Tiles show a plain gradient in Glass style.** The wallpaper could not be loaded or is still loading. Animated wallpaper tools are not supported.
- **The speed test times out or reports no connection.** Confirm that the PC can reach `https://speed.cloudflare.com` and click **Retry**. A stopped or failed run keeps the last completed readings.

## Stack

| Layer | Technology |
| --- | --- |
| Desktop manager and widgets | [Rust](https://www.rust-lang.org/), [Win32](https://learn.microsoft.com/en-us/windows/win32/), GDI and DWM |
| Liquid glass | Rust CPU renderer, Windows `IDesktopWallpaper` and Windows Imaging |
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

*Illustration of the Layout page. Watch the [demo video](#demo) for a walkthrough.*

Serve the repository root with a local static server to try [the early manager prototype](index.html) and [desktop simulation](desktop.html). Media controls and Show Desktop are simulated in these pages.

</details>

## Beta status

Hands-on Windows validation is still needed for mixed-DPI dragging, Show Desktop, Explorer restart recovery, and live media controls. Liquid glass also needs testing across wallpaper fit modes, multiple monitors and display scaling levels. Public signed setup, live background blur of windows, and local MCP controls remain pending. Beta 2 (`v1.0.0-beta.2`) is the first published portable build that includes liquid glass; you can also [build from source](#build-from-source).

## Acknowledgements

The liquid glass effect is adapted from [ybouane/liquidglass](https://github.com/ybouane/liquidglass), whose `package.json` declares the MIT licence.

## License

The source is publicly visible. The project has not yet selected an open-source license.

DeskTiles was created by the author of [abuAbdur-rahman/win-widget](https://github.com/abuAbdur-rahman/win-widget/). Download published Windows executables from [neomemb/win-widget Releases](https://github.com/neomemb/win-widget/releases).

[releases]: https://github.com/neomemb/win-widget/releases
[issues]: https://github.com/abuAbdur-rahman/win-widget/issues
[latest release]: https://github.com/neomemb/win-widget/releases
