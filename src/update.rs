use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;

const CHANNEL: &str =
    "https://api.github.com/repos/abuAbdur-rahman/win-widget/releases?per_page=30";
const INSTALLER: &str = "DeskTiles-Windows-x64-Setup.exe";
const SIGNATURE: &str = "DeskTiles-Windows-x64-Setup.exe.minisig";
const PUBLIC_KEY: Option<&str> = option_env!("DESKTILES_UPDATE_PUBLIC_KEY");
fn public_key() -> Option<&'static str> {
    PUBLIC_KEY.filter(|key| !key.trim().is_empty())
}

const MAX_INSTALLER: usize = 32 * 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

pub struct Available {
    version: Version,
}

pub enum Event {
    Current,
    Available(Available),
    Status(&'static str),
    Ready(PathBuf),
    Failed(String),
}

pub fn check() -> Receiver<Event> {
    start(|agent, events| {
        let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
        let mut response = agent.get(CHANNEL).call()?;
        let releases: Vec<Release> = response
            .body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_json()?;
        let newest = releases
            .into_iter()
            .filter(|release| !release.draft && (!release.prerelease || !current.pre.is_empty()))
            .filter_map(|release| {
                let version = Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
                let has_asset = |name| {
                    let expected = asset_url(&version, name);
                    release
                        .assets
                        .iter()
                        .any(|asset| asset.name == name && asset.browser_download_url == expected)
                };
                (version > current && has_asset(INSTALLER) && has_asset(SIGNATURE))
                    .then_some(version)
            })
            .max();
        let event = match newest {
            Some(version) if public_key().is_some() => Event::Available(Available { version }),
            Some(version) => Event::Failed(format!(
                "Version {version} is available. This build has no update verification key."
            )),
            None => Event::Current,
        };
        let _ = events.send(event);
        Ok(())
    })
}

impl Available {
    pub fn version(&self) -> &Version {
        &self.version
    }
}

pub fn download(update: Available) -> Receiver<Event> {
    start(move |agent, events| {
        let key = PublicKey::from_base64(
            public_key()
                .ok_or("Update verification key is missing")?
                .trim(),
        )?;
        let installer_url = asset_url(&update.version, INSTALLER);
        let signature_url = asset_url(&update.version, SIGNATURE);
        let signature = get_bytes(agent, &signature_url, 8192)?;
        let signature = Signature::decode(std::str::from_utf8(&signature)?)?;
        let installer = get_bytes(agent, &installer_url, MAX_INSTALLER)?;
        let _ = events.send(Event::Status("Verifying update signature…"));
        key.verify(&installer, &signature, false)?;
        if signature.trusted_comment() != format!("DeskTiles {}", update.version) {
            return Err("Signature does not match this release version".into());
        }

        let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?;
        let folder = PathBuf::from(local)
            .join("DeskTiles")
            .join("updates")
            .join(update.version.to_string());
        std::fs::create_dir_all(&folder)?;
        let path = folder.join(INSTALLER);
        let temporary = path.with_extension("tmp");
        std::fs::write(&temporary, installer)?;
        std::fs::rename(temporary, &path)?;
        let _ = events.send(Event::Ready(path));
        Ok(())
    })
}

fn get_bytes(
    agent: &ureq::Agent,
    url: &str,
    limit: usize,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut response = agent.get(url).call()?;
    let mut data = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut data)?;
    if data.len() > limit {
        return Err("Release asset exceeded its size limit".into());
    }
    Ok(data)
}

fn asset_url(version: &Version, file: &str) -> String {
    format!("https://github.com/abuAbdur-rahman/win-widget/releases/download/v{version}/{file}")
}

fn start(
    work: impl FnOnce(&ureq::Agent, &Sender<Event>) -> Result<(), Box<dyn std::error::Error>>
    + Send
    + 'static,
) -> Receiver<Event> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let config = ureq::Agent::config_builder()
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            )
            .https_only(true)
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent("DeskTiles Windows updater")
            .build();
        if let Err(error) = work(&config.into(), &sender) {
            let _ = sender.send(Event::Failed(format!("Update failed: {error}")));
        }
    });
    receiver
}
