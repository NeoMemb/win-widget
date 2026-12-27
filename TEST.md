# Test report: Speed test widget vs. fast.com

DeskTiles' **Speed test** widget was checked against [fast.com](https://fast.com/) from the same Windows desktop session. DeskTiles measured **18.8 Mbps** for download; fast.com displayed **19 Mbps**, which is the same value rounded to a whole number.

This is a single spot check, not a controlled benchmark. The screenshots and readings are recorded below so the comparison can be reviewed and repeated.

## Results at a glance

| Metric | DeskTiles Speed test | fast.com | Comparison |
| --- | --- | --- | --- |
| Download | 18.8 Mbps | 19 Mbps | Agreement within fast.com's whole-number display rounding |
| Upload | 13.7 Mbps | Not shown in the captured view | No comparison recorded |
| Latency | 198 ms | Not shown in the captured view | No comparison recorded |
| Jitter | 25 ms | Not shown in the captured view | No comparison recorded |

- The difference in download readings is **0.2 Mbps** (about **1.1%** of 19 Mbps).
- Rounded to a whole number, DeskTiles' 18.8 Mbps reading is **19 Mbps**, matching the value shown by fast.com.
- The DeskTiles tile shows **4m ago**, meaning this was the last completed result from about four minutes before the capture.

## Screenshots

### DeskTiles Speed test widget

![DeskTiles Speed test widget showing Download 18.8 Mbps, Upload 13.7 Mbps, Latency 198 ms, and Jitter 25 ms](docs/images/speed-test-tile.png)

*DeskTiles showing the last completed test: Download 18.8 Mbps, Upload 13.7 Mbps, Latency 198 ms, and Jitter 25 ms.*

### fast.com reference

![fast.com speed test summary showing 19 Mbps](docs/images/speed-test-fastcom.png)

*fast.com's summary from the same comparison session. The collapsed view shows only download speed and rounds it to a whole number. Select **Show more info** to see the remaining metrics.*

## How the measurements differ

| | DeskTiles Speed test | fast.com |
| --- | --- | --- |
| Measurement service | Cloudflare speed endpoints | Netflix fast.com servers |
| Download and upload | Separate tests with six parallel streams per direction | Browser-run test against fast.com |
| Displayed precision | One decimal place for speeds; whole milliseconds for latency and jitter | Whole-number Mbps in the summary view |
| Extra metrics | Download, upload, latency, and jitter are always shown | Upload, latency, and other details are behind **Show more info** |

DeskTiles measures latency and jitter first using repeated small requests, then runs parallel download and upload streams with a warm-up period and a fixed measurement window. Each service uses different servers and browser/platform behavior, so matching readings are a useful sanity check rather than proof that both tools compute exactly the same thing.

## Reproducing the check

1. Enable **Speed test** in DeskTiles' **Desktop** manager if it is hidden. The widget starts one test per app session when first shown, or press **Start** to run another test.
2. On the same machine and network connection, open [fast.com](https://fast.com/) and let the test finish.
3. Compare the DeskTiles **Download** reading with fast.com's result. Run both tests close together for the most meaningful comparison, and note the **time-ago** label on the DeskTiles tile.
4. Use **Show more info** on fast.com to compare upload, latency, and any other available values.
5. For a repeatable record, capture both screens and note the date, Windows version, connection type, and any other active network use.

## Automated and manual checks

- **Automated tests:** Run `cargo test --locked` to cover the speed-test engine's calculation, failure, and cancellation behavior, plus the tile's formatting and saved-result handling.
- **Speed-test implementation:** The measurement engine is in `src/speed_test.rs`; the widget display, controls, and persistence are in `src/speed_tile.rs`.
- **General manual checks:** See [CONTRIBUTING.md](CONTRIBUTING.md#testing-a-widget-change) for the widget checklist and `scripts/Test-Local.ps1` for isolated-profile QA runs.

## Limitations

- This is one spot check on one connection. It does not establish accuracy across providers, connection types, or times of day.
- The two results were not captured in a single simultaneous test, and the DeskTiles reading was already four minutes old. Network conditions may have changed between runs.
- fast.com's summary shows whole-number Mbps, so its displayed value cannot confirm decimal-level precision.
- Upload, latency, and jitter could not be compared because they were not visible in the fast.com capture.
- The screenshots do not record the ISP, connection type, or subscribed speed.
