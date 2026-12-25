# Todo: Internet Speed Test Widget

## Milestones

1. [x] **Finalize spec and integration map**
   - Keep confirmed decisions in `MY-PLAN.md`.
   - Map all touch points: settings, widget registration, manager, layout preview, icons, appearance, timer, and input handling.

2. [~] **Extend shared app UI and compatibility**
   - Add the sixth widget accent and speedometer icon.
   - Update widget count, labels, visibility mask handling, naming, manager card/button/caption, and layout preview support.
   - Preserve compatibility with existing visibility/layout settings.

3. [ ] **Implement speed test engine**
   - Add Cloudflare latency/jitter, 6-stream download, and 6-stream upload measurements.
   - Implement the once-per-session auto-start, live progress updates, cancellation, and failure states with status codes.
   - Persist the last successful result and timestamp.

4. [ ] **Build the speed test tile**
   - Render Download/Upload/Latency/Jitter, relative time-ago label, Start/Stop/Retry button, live speed, progress, and compact failure/stopped states.
   - Add DPI-aware action hit-testing for the button.

5. [ ] **Wire lifecycle into the desktop app**
   - Connect timer polling/invalidation, click handling, cursor feedback, auto-start on first visibility, and manager/settings integration.

6. [ ] **Verify the implementation**
   - Run `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked`.
   - Run local QA with `scripts/Test-Local.ps1`, checking auto-start, live values, Stop, failure/Retry, persistence, time-ago, and layout/visibility compatibility.
   - Update this checklist and `MY-PLAN.md` if any spec detail changes.
