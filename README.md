# DeskTiles

A Windows desktop widget concept with one per-user host, a separate manager and a local MCP interface. Open `index.html` for the manager and `desktop.html` for the Windows desktop simulation. Serve the folder from a local static server to share visibility settings across both pages. All four widgets are visible on a fresh launch. Clocks and the Lagos date are live. Media controls and Show Desktop are simulated.

## Next native milestone

Use Rust and the Microsoft `windows` crate to prove that a single widget stays visible after the Windows 11 24H2 three-finger Show Desktop gesture, Win+D and the taskbar Show Desktop button. Verify a foreground app covers it normally and the clock recovers after Explorer restarts. Use Rainmeter’s On Desktop mode and its 24H2 fix as behavior references.

Use Tauri for the manager if we keep the HTML/CSS interface. GPUI is an option for a Rust-rendered manager. Both require separate Windows shell work for widget placement and Show Desktop behavior. After the native test passes, connect the manager and an on-demand stdio MCP server to the shared host. Add media session controls after the clock and date.

See [RESEARCH.md](RESEARCH.md) for the Windows shell findings and framework decision.
