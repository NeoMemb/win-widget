# DeskTiles research

## Decision

Use **Rust for the native Windows host and MCP server, and Tauri v2 for the manager**. The native host requires **no C# code, .NET SDK, or .NET runtime**. Microsoft’s Rust `windows` crate exposes the Win32 APIs needed to manage native windows and the WinRT APIs used for system media sessions. C#/.NET was an earlier implementation option and has no planned role in this stack.

| Component | Technology | Responsibility |
| --- | --- | --- |
| Desktop host | Rust + Microsoft `windows` crate | One background process per signed-in user. Owns widget windows, desktop placement, display changes, and recovery after Explorer restarts. |
| Built-in widgets | Native rendering, with Direct2D and DirectWrite as candidates | Draw the Lagos clock, Toronto clock, date, and media controls. Share state and rendering resources across cards. |
| Manager | Tauri v2 + HTML/CSS/TypeScript | Reuse the preview design. Show all installed widgets on launch and let users enable, arrange, resize, and inspect them. It communicates with the host over local IPC. Closing the manager leaves the widgets running. |
| MCP server | Rust + local stdio | AI clients launch it on demand. It uses the same host operations as the manager to list, create, preview, and update widget definitions. Start with validated layouts and approved data sources. |
| Optional custom widgets | Isolated web content | Consider after the built-ins. HTML/CSS/JS can extend visual flexibility with explicit permissions for host capabilities. |

Tauri uses **Microsoft Edge WebView2** on Windows. The manager needs that runtime, and the Windows development setup uses Microsoft C++ Build Tools. Those build tools are distinct from .NET and do not require writing application code in C++. The native widget host can run without the manager or its WebView2 process.

**GPUI** is a viable alternative for a Rust-rendered manager. It is GPU accelerated and its upstream README describes it as pre-1.0. Choosing it would mean rebuilding the HTML UI. Keep it as an option if a browser-free manager becomes a priority. Neither framework supplies the Windows Show Desktop behavior by itself.

## Windows desktop research

Microsoft maps the three-finger touchpad swipe down to **Show Desktop**. Windows can minimize eligible windows and move the desktop forward in the window order. Removing a widget’s minimize button or taskbar entry alone cannot guarantee visibility.

- **Rainmeter is the reference for the first native prototype.** Its On Desktop mode is documented to remain visible during Win+D and sit behind regular apps. The project shipped a Windows 11 24H2 Show Desktop fix in 4.5.22. A maintainer describes observing foreground changes and adjusting skin window order. Study the merged 24H2 fix and validate the behavior on the target build.
- **Explorer’s WorkerW wallpaper layer** is a plausible experiment for display-only cards. It places content behind desktop icons, which makes interaction more involved. Lively’s 24H2 compatibility work shows that the shell arrangement can change across Windows releases.
- **Desktop folder and HTML.** Explorer exposes Desktop folder entries as shell items. Windows XP’s Active Desktop could embed HTML directly, but that documented feature does not carry forward to Windows 11. A saved widget definition can be loaded by our host.
- **Windows Widgets API** targets the Widgets Board, a separate surface from the desktop revealed by the swipe.
- **A per-user process fits the job.** Windows services run in Session 0. Start the host in the signed-in user’s interactive session so it can own the desktop widget windows.

## First native milestone

1. Test Rainmeter’s On Desktop mode as a baseline on Windows 11 24H2.
2. Build one Rust clock with a non-activating native window. Verify it sits behind ordinary apps and stays out of the taskbar and Alt+Tab.
3. With an app covering the clock, test the actual three-finger swipe, Win+D, and the taskbar Show Desktop button. Confirm the clock is visible and the app covers it again when restored.
4. Test a clickable widget control, Explorer restart, sleep and resume, and display scaling. Record the Windows build and any flicker.
5. Once the desktop behavior is verified, wire up the Tauri manager and MCP. Use Africa/Lagos for Nigeria and America/Toronto for Eastern time with seasonal EST/EDT. Add Now Playing through Windows media sessions for players that expose compatible controls.

The current HTML screens simulate Show Desktop and media actions. Native behavior and the touchpad gesture are still unverified on the target Windows machine.

## Sources

- [Microsoft Rust for Windows](https://learn.microsoft.com/en-us/windows/dev-environment/rust/rust-for-windows)
- [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) and [GPUI upstream README](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md)
- [Microsoft touchpad gestures](https://support.microsoft.com/en-us/windows/hardware/input-devices/touch-gestures-for-windows) and [Show Desktop window order](https://devblogs.microsoft.com/oldnewthing/20241021-00/?p=110393)
- [Rainmeter On Desktop mode](https://docs.rainmeter.net/manual/settings/skin-sections/), [maintainer explanation](https://github.com/rainmeter/rainmeter/issues/339), and [merged 24H2 fix](https://github.com/rainmeter/rainmeter/pull/413)
- [Lively releases](https://github.com/rocksdanister/lively/releases), [Active Desktop](https://learn.microsoft.com/en-us/windows/win32/lwef/active-desktop-interface), and [Windows Widgets](https://learn.microsoft.com/en-us/windows/apps/develop/widgets/)
- [Windows interactive services](https://learn.microsoft.com/en-us/windows/win32/services/interactive-services) and [Windows media sessions](https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmanager)
- [MCP stdio transport](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/specification/2026-07-28/basic/transports/stdio.mdx)
