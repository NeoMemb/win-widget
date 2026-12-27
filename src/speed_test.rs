//! Latency, jitter, download, and upload measurement against Cloudflare.
//! Runs on worker threads and reports to the tile over a channel.

use std::fmt;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

// Cloudflare publishes no limits for these endpoints and has refused larger
// requests from apps that are not browsers, so each stream asks in small pieces.
const REQUEST_BYTES: u64 = 5_000_000;
const SAMPLE: Duration = Duration::from_millis(100);

#[derive(Clone)]
pub struct Config {
    base: String,
    https_only: bool,
    streams: usize,
    warmup: Duration,
    window: Duration,
    /// A transfer that moves no bytes for this long has timed out.
    stall: Duration,
    latency_samples: usize,
}

impl Config {
    pub fn cloudflare() -> Self {
        Self {
            base: "https://speed.cloudflare.com".into(),
            https_only: true,
            streams: 6,
            warmup: Duration::from_secs(2),
            window: Duration::from_secs(8),
            stall: Duration::from_secs(5),
            latency_samples: 12,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Measurement {
    pub download: f64,
    pub upload: f64,
    pub latency: f64,
    pub jitter: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Latency,
    Download,
    Upload,
}

#[derive(Debug)]
pub enum Event {
    Progress {
        phase: Phase,
        fraction: f64,
        mbps: Option<f64>,
    },
    Latency {
        latency: f64,
        jitter: f64,
    },
    Download(f64),
    Done(Measurement),
    Failed(Failure),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    Timeout,
    Dns,
    Connect,
    Tls,
    Network,
    Status(u16),
    Save,
    Internal,
}

/// The compact row shown on the tile: a plain message and a short code.
impl fmt::Display for Failure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (message, code) = match *self {
            Self::Timeout => ("Timed out", "NET_TIMEOUT"),
            Self::Dns => ("No connection", "NET_DNS"),
            Self::Connect => ("Can't connect", "NET_CONNECT"),
            Self::Tls => ("Secure link failed", "NET_TLS"),
            Self::Network => ("Connection lost", "NET_IO"),
            Self::Save => ("Couldn't save result", "SAVE_ERR"),
            Self::Internal => ("Test ended early", "APP_ERR"),
            Self::Status(status) => {
                let message = match status {
                    429 => "Cloudflare busy",
                    500..=599 => "Cloudflare error",
                    _ => "Request refused",
                };
                return write!(out, "{message} · HTTP_{status}");
            }
        };
        write!(out, "{message} · {code}")
    }
}

impl From<ureq::Error> for Failure {
    fn from(error: ureq::Error) -> Self {
        match error {
            ureq::Error::StatusCode(status) => Self::Status(status),
            ureq::Error::Timeout(_) => Self::Timeout,
            ureq::Error::HostNotFound => Self::Dns,
            ureq::Error::ConnectionFailed => Self::Connect,
            ureq::Error::Tls(_) | ureq::Error::NativeTls(_) => Self::Tls,
            ureq::Error::Io(error) => error.into(),
            _ => Self::Network,
        }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Self::Timeout,
            io::ErrorKind::ConnectionRefused => Self::Connect,
            _ => Self::Network,
        }
    }
}

enum Stop {
    Cancelled,
    Failed(Failure),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

/// Runs one test in the background. Setting `cancel` ends it without a result.
pub fn spawn(config: Config, cancel: Arc<AtomicBool>, events: Sender<Event>) -> io::Result<()> {
    thread::Builder::new()
        .name("DeskTiles speed test".into())
        .spawn(move || match run(&config, &cancel, &events) {
            Ok(result) => {
                let _ = events.send(Event::Done(result));
            }
            Err(Stop::Failed(failure)) => {
                let _ = events.send(Event::Failed(failure));
            }
            Err(Stop::Cancelled) => {}
        })
        .map(|_| ())
}

fn run(config: &Config, cancel: &AtomicBool, events: &Sender<Event>) -> Result<Measurement, Stop> {
    let (latency, jitter) = latency(config, cancel, events)?;
    let _ = events.send(Event::Latency { latency, jitter });
    let download = transfer(config, Phase::Download, cancel, events)?;
    let _ = events.send(Event::Download(download));
    let upload = transfer(config, Phase::Upload, cancel, events)?;
    Ok(Measurement {
        download,
        upload,
        latency,
        jitter,
    })
}

fn agent(config: &Config, timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .https_only(config.https_only)
        .timeout_global(Some(timeout))
        .max_idle_connections(config.streams)
        .max_idle_connections_per_host(config.streams)
        .user_agent(concat!("DeskTiles/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), Stop> {
    if cancel.load(Ordering::Relaxed) {
        Err(Stop::Cancelled)
    } else {
        Ok(())
    }
}

fn latency(
    config: &Config,
    cancel: &AtomicBool,
    events: &Sender<Event>,
) -> Result<(f64, f64), Stop> {
    let agent = agent(config, config.stall);
    let url = format!("{}/__down?bytes=0", config.base);
    let mut samples = Vec::with_capacity(config.latency_samples);
    // Request 0 opens the connection and is not counted.
    for request in 0..=config.latency_samples {
        check_cancel(cancel)?;
        let _ = events.send(Event::Progress {
            phase: Phase::Latency,
            fraction: request as f64 / (config.latency_samples + 1) as f64,
            mbps: None,
        });
        let started = Instant::now();
        let mut response = agent.get(&url).call().map_err(Failure::from)?;
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        // Reading the empty body returns the connection to the pool.
        response.body_mut().read_to_vec().map_err(Failure::from)?;
        if request > 0 {
            samples.push(elapsed);
        }
    }
    Ok(latency_and_jitter(&samples))
}

/// Median round trip, and the mean change between consecutive round trips.
fn latency_and_jitter(samples: &[f64]) -> (f64, f64) {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    let median = match sorted.len() {
        0 => 0.0,
        length if length % 2 == 0 => (sorted[middle - 1] + sorted[middle]) / 2.0,
        _ => sorted[middle],
    };
    let jitter = if samples.len() < 2 {
        0.0
    } else {
        let changes: f64 = samples
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .sum();
        changes / (samples.len() - 1) as f64
    };
    (median, jitter)
}

fn mbps(bytes: u64, elapsed: Duration) -> f64 {
    bytes as f64 * 8.0 / 1_000_000.0 / elapsed.as_secs_f64().max(0.001)
}

/// State shared by the parallel streams of one direction.
struct Streams<'a> {
    bytes: AtomicU64,
    stop: AtomicBool,
    failure: Mutex<Option<Failure>>,
    cancel: &'a AtomicBool,
}

impl Streams<'_> {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.cancel.load(Ordering::Relaxed)
    }

    fn failure(&self) -> Option<Failure> {
        *self
            .failure
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn fail(&self, failure: Failure) {
        self.failure
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get_or_insert(failure);
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn transfer(
    config: &Config,
    phase: Phase,
    cancel: &AtomicBool,
    events: &Sender<Event>,
) -> Result<f64, Stop> {
    check_cancel(cancel)?;
    let length = config.warmup + config.window;
    // Outlives the phase, so only a request that is truly stuck reaches it.
    let agent = agent(config, length + config.stall);
    let streams = Streams {
        bytes: AtomicU64::new(0),
        stop: AtomicBool::new(false),
        failure: Mutex::new(None),
        cancel,
    };
    thread::scope(|scope| {
        for _ in 0..config.streams {
            scope.spawn(|| stream(config, &agent, phase, &streams));
        }
        let result = measure(config, phase, &streams, events);
        streams.stop.store(true, Ordering::Relaxed);
        result
    })
}

fn measure(
    config: &Config,
    phase: Phase,
    streams: &Streams,
    events: &Sender<Event>,
) -> Result<f64, Stop> {
    let length = config.warmup + config.window;
    let started = Instant::now();
    let mut baseline = None;
    let mut last = (0, Duration::ZERO);
    loop {
        thread::sleep(SAMPLE);
        check_cancel(streams.cancel)?;
        if let Some(failure) = streams.failure() {
            return Err(failure.into());
        }
        let elapsed = started.elapsed();
        let bytes = streams.bytes.load(Ordering::Relaxed);
        if bytes != last.0 {
            last = (bytes, elapsed);
        } else if elapsed - last.1 >= config.stall {
            return Err(Failure::Timeout.into());
        }
        let speed = match baseline {
            Some((from, at)) if elapsed > at => mbps(bytes - from, elapsed - at),
            _ => mbps(bytes, elapsed),
        };
        if elapsed >= length {
            return match baseline {
                Some((from, _)) if bytes > from => Ok(speed),
                _ => Err(Failure::Timeout.into()),
            };
        }
        if baseline.is_none() && elapsed >= config.warmup {
            baseline = Some((bytes, elapsed));
        }
        let _ = events.send(Event::Progress {
            phase,
            fraction: elapsed.as_secs_f64() / length.as_secs_f64(),
            mbps: (bytes > 0).then_some(speed),
        });
    }
}

/// Repeats requests until the phase ends. An HTTP refusal ends the test at once;
/// a dropped connection gets one more try.
fn stream(config: &Config, agent: &ureq::Agent, phase: Phase, streams: &Streams) {
    let mut dropped = false;
    while !streams.stopped() {
        let result = if phase == Phase::Upload {
            upload(config, agent, streams)
        } else {
            download(config, agent, streams)
        };
        match result {
            Ok(()) => dropped = false,
            Err(_) if streams.stopped() => return,
            Err(failure @ Failure::Status(_)) => return streams.fail(failure),
            Err(failure) if dropped => return streams.fail(failure),
            Err(_) => {
                dropped = true;
                thread::sleep(SAMPLE);
            }
        }
    }
}

fn download(config: &Config, agent: &ureq::Agent, streams: &Streams) -> Result<(), Failure> {
    let url = format!("{}/__down?bytes={REQUEST_BYTES}", config.base);
    let mut response = agent.get(&url).call()?;
    let mut body = response.body_mut().as_reader();
    let mut buffer = [0_u8; 32 * 1024];
    while !streams.stopped() {
        let read = body.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        streams.bytes.fetch_add(read as u64, Ordering::Relaxed);
    }
    Ok(())
}

/// A request body of zeros that counts what the connection takes from it.
struct Payload<'a, 'b> {
    remaining: u64,
    streams: &'a Streams<'b>,
}

impl Read for Payload<'_, '_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.streams.stopped() {
            return Err(io::Error::other("speed test stopped"));
        }
        let length = buffer.len().min(self.remaining as usize);
        buffer[..length].fill(0);
        self.remaining -= length as u64;
        self.streams
            .bytes
            .fetch_add(length as u64, Ordering::Relaxed);
        Ok(length)
    }
}

fn upload(config: &Config, agent: &ureq::Agent, streams: &Streams) -> Result<(), Failure> {
    let url = format!("{}/__up", config.base);
    let mut payload = Payload {
        remaining: REQUEST_BYTES,
        streams,
    };
    let mut response = agent
        .post(&url)
        .header("Content-Type", "application/octet-stream")
        .header("Content-Length", REQUEST_BYTES.to_string())
        .send(ureq::SendBody::from_reader(&mut payload))?;
    response.body_mut().read_to_vec()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;

    /// A stand-in for speed.cloudflare.com on the loopback interface.
    fn serve(download_status: u16, uploaded: Arc<AtomicU64>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || {
            for socket in listener.incoming().flatten() {
                let uploaded = uploaded.clone();
                thread::spawn(move || answer(socket, download_status, &uploaded));
            }
        });
        format!("http://{address}")
    }

    fn answer(socket: TcpStream, download_status: u16, uploaded: &AtomicU64) -> Option<()> {
        let mut reader = BufReader::new(socket.try_clone().ok()?);
        let mut socket = socket;
        loop {
            let mut request = String::new();
            if reader.read_line(&mut request).ok()? == 0 {
                return None;
            }
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).ok()?;
                if line.trim().is_empty() {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse::<u64>().ok()?;
                }
            }
            let copied = io::copy(&mut (&mut reader).take(length), &mut io::sink()).ok()?;
            uploaded.fetch_add(copied, Ordering::Relaxed);
            let bytes: u64 = request
                .split_once("bytes=")
                .and_then(|(_, rest)| rest.split_whitespace().next()?.parse().ok())
                .unwrap_or(0);
            let status = if bytes > 0 { download_status } else { 200 };
            let bytes = if status == 200 { bytes } else { 0 };
            write!(
                socket,
                "HTTP/1.1 {status} Test\r\nContent-Length: {bytes}\r\n\r\n"
            )
            .ok()?;
            io::copy(&mut io::repeat(0).take(bytes), &mut socket).ok()?;
        }
    }

    fn config(base: String) -> Config {
        Config {
            base,
            https_only: false,
            warmup: Duration::from_millis(200),
            window: Duration::from_millis(600),
            stall: Duration::from_secs(3),
            ..Config::cloudflare()
        }
    }

    fn collect(config: Config, cancel: Arc<AtomicBool>) -> Vec<Event> {
        let (sender, receiver) = mpsc::channel();
        spawn(config, cancel, sender).unwrap();
        receiver.iter().collect()
    }

    #[test]
    fn measures_all_four_values() {
        let uploaded = Arc::new(AtomicU64::new(0));
        let base = serve(200, uploaded.clone());
        let events = collect(config(base), Arc::new(AtomicBool::new(false)));
        let Some(Event::Done(result)) = events.last() else {
            panic!("no result: {:?}", events.last());
        };
        assert!(result.download > 0.0 && result.upload > 0.0, "{result:?}");
        assert!(result.latency > 0.0 && result.jitter >= 0.0, "{result:?}");
        assert!(uploaded.load(Ordering::Relaxed) > 0);
        for wanted in [Phase::Latency, Phase::Download, Phase::Upload] {
            assert!(
                events.iter().any(
                    |event| matches!(event, Event::Progress { phase, .. } if *phase == wanted)
                )
            );
        }
    }

    #[test]
    fn refusal_reports_the_status_code() {
        let base = serve(429, Arc::default());
        let events = collect(config(base), Arc::new(AtomicBool::new(false)));
        assert!(matches!(
            events.last(),
            Some(Event::Failed(Failure::Status(429)))
        ));
    }

    #[test]
    fn unreachable_server_fails() {
        // Bind then drop, so nothing is listening on the port.
        let address = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let events = collect(
            config(format!("http://{address}")),
            Arc::new(AtomicBool::new(false)),
        );
        assert!(matches!(events.last(), Some(Event::Failed(_))));
    }

    #[test]
    fn cancelling_ends_without_a_result() {
        let base = serve(200, Arc::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        let mut long = config(base);
        long.window = Duration::from_secs(30);
        spawn(long, cancel.clone(), sender).unwrap();
        receiver
            .iter()
            .find(|event| {
                matches!(
                    event,
                    Event::Progress {
                        phase: Phase::Download,
                        ..
                    }
                )
            })
            .unwrap();
        cancel.store(true, Ordering::Relaxed);
        let started = Instant::now();
        let rest: Vec<Event> = receiver.iter().collect();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(
            !rest
                .iter()
                .any(|event| matches!(event, Event::Done(_) | Event::Failed(_)))
        );
    }

    #[test]
    fn latency_is_the_median_and_jitter_the_mean_change() {
        assert_eq!(
            latency_and_jitter(&[10.0, 30.0, 20.0, 100.0]),
            (25.0, 36.666666666666664)
        );
        assert_eq!(latency_and_jitter(&[5.0, 9.0, 7.0]), (7.0, 3.0));
        assert_eq!(latency_and_jitter(&[5.0]), (5.0, 0.0));
    }

    #[test]
    fn failure_rows_stay_short() {
        assert_eq!(Failure::Timeout.to_string(), "Timed out · NET_TIMEOUT");
        assert_eq!(
            Failure::Status(429).to_string(),
            "Cloudflare busy · HTTP_429"
        );
    }
}
