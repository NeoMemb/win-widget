use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;

const CHANNEL: &str =
    "https://api.github.com/repos/neomemb/win-widget/releases?per_page=30";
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
    NoReleases,
    Available(Available),
    Manual {
        version: Version,
        reason: &'static str,
    },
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
        let event = select_update(&current, releases, public_key().is_some());
        let _ = events.send(event);
        Ok(())
    })
}

fn select_update(current: &Version, releases: Vec<Release>, has_key: bool) -> Event {
    let newest = releases
        .into_iter()
        .filter(|release| !release.draft && (!release.prerelease || !current.pre.is_empty()))
        .filter_map(|release| {
            let version = Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
            Some((version, release))
        })
        .max_by(|(left, _), (right, _)| left.cmp_precedence(right));
    let Some((version, release)) = newest else {
        return Event::NoReleases;
    };
    if !version.cmp_precedence(current).is_gt() {
        return Event::Current;
    }

    let has_asset = |name| {
        let expected = asset_url(&version, name);
        release
            .assets
            .iter()
            .any(|asset| asset.name == name && asset.browser_download_url == expected)
    };
    if !has_asset(INSTALLER) || !has_asset(SIGNATURE) {
        Event::Manual {
            version,
            reason: "No signed installer is attached.",
        }
    } else if !has_key {
        Event::Manual {
            version,
            reason: "This copy has no update verification key.",
        }
    } else {
        Event::Available(Available { version })
    }
}

pub fn release_url(version: &Version) -> String {
    format!("https://github.com/neomemb/win-widget/releases/tag/v{version}")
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
    format!("https://github.com/neomemb/win-widget/releases/download/v{version}/{file}")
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

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, names: &[&str], draft: bool) -> Release {
        let version = Version::parse(tag).unwrap();
        Release {
            tag_name: format!("v{tag}"),
            draft,
            prerelease: !version.pre.is_empty(),
            assets: names
                .iter()
                .map(|name| Asset {
                    name: (*name).to_owned(),
                    browser_download_url: asset_url(&version, name),
                })
                .collect(),
        }
    }

    #[test]
    fn reports_latest_portable_release_instead_of_up_to_date() {
        let current = Version::parse("0.0.1-alpha.3").unwrap();
        let releases = vec![
            release("1.0.0-alpha.4", &["DeskTiles-Windows-x64.zip"], false),
            release("1.0.0-alpha.5", &[INSTALLER, SIGNATURE], true),
        ];
        assert!(matches!(
            select_update(&current, releases, false),
            Event::Manual { version, .. } if version == Version::parse("1.0.0-alpha.4").unwrap()
        ));
    }

    #[test]
    fn only_offers_install_when_both_assets_and_key_are_present() {
        let current = Version::parse("1.0.0-alpha.4").unwrap();
        assert!(matches!(
            select_update(
                &current,
                vec![release("1.0.0-alpha.5", &[INSTALLER, SIGNATURE], false)],
                true
            ),
            Event::Available(_)
        ));
        assert!(matches!(
            select_update(
                &current,
                vec![release("1.0.0-alpha.5", &[INSTALLER], false)],
                true
            ),
            Event::Manual { .. }
        ));
        assert!(matches!(
            select_update(
                &current,
                vec![release("1.0.0-alpha.5", &[INSTALLER, SIGNATURE], false)],
                false
            ),
            Event::Manual { .. }
        ));
    }

    #[test]
    fn points_downloads_at_project_release_channel() {
        let version = Version::parse("1.0.0").unwrap();
        assert_eq!(
            release_url(&version),
            "https://github.com/neomemb/win-widget/releases/tag/v1.0.0"
        );
        assert_eq!(
            asset_url(&version, INSTALLER),
            "https://github.com/neomemb/win-widget/releases/download/v1.0.0/DeskTiles-Windows-x64-Setup.exe"
        );
        assert!(CHANNEL.contains("neomemb/win-widget"));
    }

    #[test]
    fn distinguishes_current_from_an_empty_release_channel() {
        let alpha = Version::parse("1.0.0-alpha.4").unwrap();
        let stable = Version::parse("1.0.0").unwrap();
        assert!(matches!(
            select_update(&alpha, vec![release("1.0.0-alpha.4", &[], false)], false),
            Event::Current
        ));
        assert!(matches!(
            select_update(&stable, vec![release("1.0.0-alpha.4", &[], false)], false),
            Event::NoReleases
        ));
    }
}
