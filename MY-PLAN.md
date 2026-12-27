# Speed Test Widget — Confirmed Plan

## Decisions

1. **Measurement backend**
   - Use Cloudflare's public speed endpoints only (`speed.cloudflare.com/__down` and `/__up`).
   - No API key, configuration, or alternate provider in the first version.

2. **Metrics**
   - One test measures and displays all four values: Download (Mbps), Upload (Mbps), Latency (ms), and Jitter (ms).
   - Results update live during a test rather than showing static placeholders.

3. **Test behavior**
   - Automatically start one test when the widget first becomes visible in an app session.
   - Update the results live as each phase runs.
   - Re-test only when the user presses Start; no scheduled background re-tests.

4. **Test methodology and data usage**
   - Use 6 parallel streams for download and upload.
   - Use approximately 2 seconds of warmup plus an 8-second measurement window per direction.
   - Provide Start/Stop controls so the user can cancel a run.

5. **Latency and jitter calculation**
   - Make about 12 tiny empty requests to Cloudflare after a warmup.
   - Latency is the median round-trip time.
   - Jitter is the mean absolute difference between consecutive round-trip samples.
   - Latency/jitter run before the download and upload phases.

6. **Last successful result and timestamp**
   - Persist the last fully completed test result across app restarts.
   - Persist when the result was recorded and show a relative "time ago" label.
   - On startup, display the saved result until the automatic test completes.
   - Failed or cancelled runs must not overwrite the saved result.

7. **Failure presentation**
   - Show a compact structured failure row with a plain message and a short code (e.g. `Timed out · NET_TIMEOUT`, `Cloudflare busy · HTTP_429`).
   - Keep the message concise so it fits without clipping, and offer a Retry button.

8. **Last result during failure**
   - Keep the last successful four values and "time ago" visible (possibly dimmed) alongside the failure status row.

9. **User-initiated stop**
   - Pressing Stop cancels the run, discards partial measurements, and shows a neutral `Stopped` status with no error code.
   - The last successful values and "time ago" stay visible, and the button returns to Start.

10. **Display formatting**
   - Download/Upload: Mbps with 1 decimal place.
   - Latency/Jitter: milliseconds rounded to whole numbers.
   - Result age: compact relative labels (`just now`, `5m ago`, `2h ago`, `3d ago`).

11. **Auto-start lifecycle**
   - Auto-start only once per app session, the first time the widget becomes visible (including at startup if visible).
   - Toggling the widget off and back on does not automatically start another test; the user can press Start.
   - If hidden during a running test, let the test finish and save the result.

## Implementation Notes

- Each stream requests 5 MB at a time. Cloudflare publishes no limits for these endpoints and has been reported to refuse larger requests from non-browser apps with HTTP 403 or 429.
- The app identifies itself as `DeskTiles/<version>` and does not send a browser `Referer`.
- An HTTP error ends the test at once. A dropped connection is retried once within the stream. Five seconds with no data is a timeout.
- The Speed test tile stays hidden by default; auto-start happens when it is first shown.

## Derived Behavior

- Failed tests do not retry automatically; the user must press Retry.
- Only fully completed tests update the saved result/timestamp.
