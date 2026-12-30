//! Game updates from GitHub Releases, offered and installed as Gallean does it (see
//! `licenses/GALLEAN.md`).
//!
//! The release workflow publishes, for each `vX.Y.Z` tag, one package per platform
//! (`Disciples2Rust-vX.Y.Z-<target>.zip` / `.tar.gz`: the executable plus `assets/` and
//! `licenses/`) and a `.sha256` file beside it. At startup a background thread asks GitHub
//! for the latest release; when it is newer than this build, the main menu opens a window
//! about it (`game::menus::update_prompt`).
//!
//! Installing downloads this platform's package into a folder beside the game, checks its
//! SHA-256 and unpacks it there. What it holds then waits as "pending", and each file and
//! folder of the game that is in it is moved aside and replaced. (The running executable can
//! be moved, though not overwritten, on Windows too.) If one cannot be, all are put back. An
//! update that was interrupted half-way is finished as the game starts the next time, by
//! [`finish_previous_update`], which also removes the files moved aside. The game then
//! restarts into the new version. What is not in the package stays as it is.
//!
//! Only a packaged build (an `assets/` folder beside the executable) installs updates; for a
//! development run (`cargo run`) the window leads to the release's page instead.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};

const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/RomanNikolaenko/Disciples2Rust/releases/latest";
/// Where a release is told about and can be downloaded by hand; its tag follows.
const RELEASE_PAGE: &str = "https://github.com/RomanNikolaenko/Disciples2Rust/releases/tag/";
/// GitHub's API requires a User-Agent; a generic client name is enough.
const USER_AGENT: &str = concat!("Disciples2Rust/", env!("CARGO_PKG_VERSION"));
/// The release package target this build installs.
const TARGET: &str = if cfg!(all(windows, target_arch = "x86_64")) {
    "x86_64-pc-windows-msvc"
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "x86_64-unknown-linux-gnu"
} else {
    ""
};
const PACKAGE_EXTENSION: &str = if cfg!(windows) { ".zip" } else { ".tar.gz" };
const CHECKSUM_EXTENSION: &str = ".sha256";
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Downloads larger than this are refused (packages are a few MB).
const MAX_PACKAGE_BYTES: u64 = 1 << 30;
/// The folder an update is made ready in, beside the game; in it: what waits to take its
/// place in the game's folder, and (numbered) what it took the place of.
const STAGING_DIR: &str = ".update";
const PENDING_DIR: &str = "pending";
const PREVIOUS_DIR: &str = "previous";
const ASSETS_DIR: &str = "assets";
/// Up to version 0.2.0 what an update replaced got this name instead.
const OLD_SUFFIX: &str = ".old";

/// A release version (`major.minor.patch`), compared numerically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    major: u32,
    minor: u32,
    patch: u32,
}

impl Version {
    /// Parses `1.2.3` or `v1.2.3`; a pre-release or build suffix (`-beta`, `+meta`) is
    /// ignored.
    pub fn parse(text: &str) -> Option<Self> {
        let core = text.trim().trim_start_matches('v');
        let core = core.split(['-', '+']).next()?;
        let mut parts = core.split('.').map(|part| part.parse::<u32>().ok());
        let version = Self {
            major: parts.next()??,
            minor: parts.next()??,
            patch: parts.next()??,
        };
        parts.next().is_none().then_some(version)
    }

    /// The version of this build (from Cargo.toml).
    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self {
            major: 0,
            minor: 0,
            patch: 0,
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// This platform's package of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Package {
    name: String,
    url: String,
    checksum_url: String,
    size: u64,
}

/// The latest published release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// `None` when the release has no package (with a checksum) for this platform.
    package: Option<Package>,
}

#[cfg(test)]
impl Release {
    /// One of `version` without packages.
    pub fn of(version: Version) -> Self {
        Self {
            version,
            package: None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ReleaseJson {
    tag_name: String,
    #[serde(default)]
    assets: Vec<AssetJson>,
}

#[derive(Debug, Deserialize)]
struct AssetJson {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Reads GitHub's release description; `None` when the tag is not a version.
fn parse_release(json: ReleaseJson, target: &str) -> Option<Release> {
    let version = Version::parse(&json.tag_name)?;
    let suffix = format!("-{target}{PACKAGE_EXTENSION}");
    let package = json
        .assets
        .iter()
        .filter(|_| !target.is_empty())
        .find(|asset| asset.name.ends_with(&suffix))
        .and_then(|asset| {
            let checksum_name = format!("{}{CHECKSUM_EXTENSION}", asset.name);
            let checksum = json.assets.iter().find(|a| a.name == checksum_name)?;
            Some(Package {
                name: asset.name.clone(),
                url: asset.browser_download_url.clone(),
                checksum_url: checksum.browser_download_url.clone(),
                size: asset.size,
            })
        });
    Some(Release { version, package })
}

/// Where updating stands, as the main menu's window about it shows.
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateState {
    /// There is nothing to tell: no newer release is known (yet), or the player does not
    /// want it now.
    Idle,
    /// A newer release exists. `installable`: this build can install it (packaged,
    /// with a package for this platform).
    Available { release: Release, installable: bool },
    /// `progress` is 0–1.
    Downloading { version: Version, progress: f32 },
    /// The game's files are being replaced: from here on it cannot be canceled.
    Installing { version: Version },
    /// The new version is in place; the game must restart into it.
    Installed { version: Version },
    /// Installing failed (details are logged); the game is as it was.
    Failed { version: Version },
}

/// Checks for and installs updates in the background. Cloning shares the state.
#[derive(Debug, Clone)]
pub struct Updater {
    state: Arc<Mutex<UpdateState>>,
    /// The game folder when this is a packaged build.
    install_dir: Option<PathBuf>,
}

impl Updater {
    /// Starts checking for a newer release on a background thread.
    pub fn start() -> Self {
        let updater = Self {
            state: Arc::new(Mutex::new(UpdateState::Idle)),
            install_dir: install_dir(),
        };
        let state = Arc::clone(&updater.state);
        let packaged = updater.install_dir.is_some();
        let spawned = std::thread::Builder::new()
            .name("update check".to_owned())
            .spawn(move || *lock(&state) = check(packaged));
        if let Err(error) = spawned {
            tracing::warn!("could not start the update check: {error}");
        }
        updater
    }

    /// One that stands at `state` and checks nothing.
    #[cfg(test)]
    pub fn at(state: UpdateState) -> Self {
        Self {
            state: Arc::new(Mutex::new(state)),
            install_dir: None,
        }
    }

    pub fn state(&self) -> UpdateState {
        lock(&self.state).clone()
    }

    /// Downloads and installs the available release on a background thread. Does nothing
    /// in any other state.
    pub fn install(&self) {
        let UpdateState::Available {
            release:
                Release {
                    version,
                    package: Some(package),
                },
            installable: true,
        } = self.state()
        else {
            return;
        };
        let Some(dir) = self.install_dir.clone() else {
            return;
        };
        *lock(&self.state) = UpdateState::Downloading {
            version,
            progress: 0.0,
        };
        let state = Arc::clone(&self.state);
        let spawned = std::thread::Builder::new()
            .name("update install".to_owned())
            .spawn(move || {
                let installed = install(&dir, version, &package, &state);
                let next = match installed {
                    Ok(()) => UpdateState::Installed { version },
                    Err(_) => UpdateState::Failed { version },
                };
                match installed {
                    _ if !go_on(&state, next) => {
                        tracing::info!(%version, "update canceled");
                        let _ = fs::remove_dir_all(dir.join(STAGING_DIR));
                    }
                    Ok(()) => tracing::info!(%version, "update installed"),
                    Err(error) => tracing::error!("update failed: {error:#}"),
                }
            });
        if let Err(error) = spawned {
            tracing::error!("could not start the update: {error}");
            *lock(&self.state) = UpdateState::Failed { version };
        }
    }

    /// Whether [`Self::dismiss`] does anything: not while the game's files are replaced.
    pub fn can_dismiss(state: &UpdateState) -> bool {
        !matches!(
            state,
            UpdateState::Installing { .. } | UpdateState::Installed { .. }
        )
    }

    /// The player does not want the update now (it is offered again at the next start); a
    /// download under way is canceled.
    pub fn dismiss(&self) {
        let mut state = lock(&self.state);
        if Self::can_dismiss(&state) {
            *state = UpdateState::Idle;
        }
    }
}

fn lock(state: &Mutex<UpdateState>) -> MutexGuard<'_, UpdateState> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An update under way comes to `next`; false if it was canceled meanwhile.
fn go_on(state: &Mutex<UpdateState>, next: UpdateState) -> bool {
    let mut state = lock(state);
    let goes_on = matches!(
        *state,
        UpdateState::Downloading { .. } | UpdateState::Installing { .. }
    );
    if goes_on {
        *state = next;
    }
    goes_on
}

/// Opens the page of release `version` in the player's browser.
pub fn open_release_page(version: Version) {
    let page = release_page(version);
    let mut browser = if cfg!(windows) {
        // (Unlike `cmd /c start` it shows no console window.)
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new("xdg-open")
    };
    match browser.arg(&page).spawn() {
        Ok(_) => tracing::info!(page, "release page opened"),
        Err(error) => tracing::error!("cannot open {page}: {error}"),
    }
}

fn release_page(version: Version) -> String {
    format!("{RELEASE_PAGE}v{version}")
}

/// Where the game was started from. Asked for once, before anything is moved: Linux tells
/// where the running file is now, which after an update is among the old ones.
fn executable() -> Option<&'static Path> {
    static EXECUTABLE: OnceLock<Option<PathBuf>> = OnceLock::new();
    let found = EXECUTABLE.get_or_init(|| {
        std::env::current_exe()
            .inspect_err(|error| tracing::error!("cannot locate the executable: {error}"))
            .ok()
    });
    found.as_deref()
}

/// The game folder when this is a packaged build (`assets/` beside the executable).
fn install_dir() -> Option<PathBuf> {
    let dir = executable()?.parent()?;
    dir.join(ASSETS_DIR).is_dir().then(|| dir.to_path_buf())
}

/// Asks GitHub for the latest release and compares it with this build.
fn check(packaged: bool) -> UpdateState {
    match fetch_latest_release() {
        Ok(Some(release)) if release.version > Version::current() => {
            tracing::info!(latest = %release.version, current = %Version::current(), "update available");
            let installable = packaged && release.package.is_some();
            UpdateState::Available {
                release,
                installable,
            }
        }
        Ok(release) => {
            let latest = release.map(|r| r.version.to_string());
            tracing::info!(?latest, current = %Version::current(), "game is up to date");
            UpdateState::Idle
        }
        Err(error) => {
            tracing::warn!("update check failed: {error:#}");
            UpdateState::Idle
        }
    }
}

/// The latest release; `None` when the repository has published none yet.
fn fetch_latest_release() -> anyhow::Result<Option<Release>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(CHECK_TIMEOUT))
        .build()
        .into();
    let response = agent
        .get(LATEST_RELEASE_URL)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call();
    let mut response = match response {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(error) => return Err(error).context("GitHub release request failed"),
    };
    let json: ReleaseJson = response
        .body_mut()
        .read_json()
        .context("unreadable release description")?;
    Ok(parse_release(json, TARGET))
}

fn download_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .build()
        .into()
}

/// Downloads, verifies, unpacks and swaps in `package` of `version` inside the game folder
/// `dir`, telling `state` how far it is. Stops with an error once that is canceled.
fn install(
    dir: &Path,
    version: Version,
    package: &Package,
    state: &Mutex<UpdateState>,
) -> anyhow::Result<()> {
    let exe = executable().context("cannot locate the running executable")?;
    let exe_name = exe.file_name().context("executable has no file name")?;
    let staging = dir.join(STAGING_DIR);
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)
        .with_context(|| format!("cannot create `{}`", staging.display()))?;

    let checksum = download_agent()
        .get(&package.checksum_url)
        .header("User-Agent", USER_AGENT)
        .call()
        .context("checksum download failed")?
        .body_mut()
        .read_to_string()
        .context("unreadable checksum")?;
    let archive = staging.join(&package.name);
    download(&package.url, &archive, package.size, |progress| {
        go_on(state, UpdateState::Downloading { version, progress })
    })?;
    if !go_on(state, UpdateState::Installing { version }) {
        bail!("canceled");
    }
    verify_checksum(&archive, &checksum)?;
    let installed = install_package(dir, exe_name, &archive);
    if installed.is_err() {
        // All is as it was, and is to stay so.
        let _ = fs::remove_dir_all(&staging);
    }
    installed
}

/// Streams `url` into `dest`, reporting progress (0–1); stops with an error once that
/// returns false.
fn download(
    url: &str,
    dest: &Path,
    expected_size: u64,
    progress: impl Fn(f32) -> bool,
) -> anyhow::Result<()> {
    let response = download_agent()
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .context("package download failed")?;
    let (_, body) = response.into_parts();
    let total = body.content_length().unwrap_or(expected_size);
    let reader = body.into_with_config().limit(MAX_PACKAGE_BYTES).reader();
    let mut file =
        File::create(dest).with_context(|| format!("cannot write `{}`", dest.display()))?;
    copy(reader, &mut file, total, progress)?;
    file.sync_all()?;
    Ok(())
}

/// See [`download`]; `total` bytes are expected (0: it is not known how many).
fn copy(
    mut from: impl Read,
    to: &mut impl Write,
    total: u64,
    progress: impl Fn(f32) -> bool,
) -> anyhow::Result<()> {
    let mut buffer = vec![0; 64 * 1024];
    let mut received = 0u64;
    loop {
        let read = from
            .read(&mut buffer)
            .context("package download interrupted")?;
        if read == 0 {
            return Ok(());
        }
        to.write_all(&buffer[..read])?;
        received += read as u64;
        let share = received as f64 / total.max(received) as f64;
        if !progress(if total > 0 { share as f32 } else { 0.0 }) {
            bail!("canceled");
        }
    }
}

/// Checks `file` against a `sha256sum` line (`<hex>  <name>`).
fn verify_checksum(file: &Path, checksum: &str) -> anyhow::Result<()> {
    let expected = checksum
        .split_whitespace()
        .next()
        .context("empty checksum file")?
        .to_ascii_lowercase();
    let actual = sha256_hex(file)?;
    if actual != expected {
        bail!("checksum mismatch: expected {expected}, got {actual}");
    }
    Ok(())
}

fn sha256_hex(path: &Path) -> anyhow::Result<String> {
    let mut file = File::open(path).with_context(|| format!("cannot read `{}`", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Unpacks a zip package (Windows). Entries escaping `dest` are rejected by the crate.
#[cfg(windows)]
fn extract(archive: &Path, dest: &Path) -> anyhow::Result<()> {
    let file = File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file).context("not a zip package")?;
    zip.extract(dest).context("cannot unpack the package")?;
    Ok(())
}

/// Unpacks a tar.gz package (Linux). Entries escaping `dest` are skipped by the crate.
#[cfg(not(windows))]
fn extract(archive: &Path, dest: &Path) -> anyhow::Result<()> {
    let file = File::open(archive)?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    tar.unpack(dest).context("cannot unpack the package")?;
    Ok(())
}

/// The folder holding the executable and `assets/`: the package's single top-level
/// folder, or the unpacked folder itself when the files sit at its root.
fn package_root(unpacked: &Path) -> anyhow::Result<PathBuf> {
    if unpacked.join(ASSETS_DIR).is_dir() {
        return Ok(unpacked.to_path_buf());
    }
    let mut folders = fs::read_dir(unpacked)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir());
    match (folders.next(), folders.next()) {
        (Some(root), None) if root.join(ASSETS_DIR).is_dir() => Ok(root),
        _ => bail!("unexpected package layout"),
    }
}

/// Unpacks `archive` and puts what is in it in place in the game folder `dir`, whose
/// executable is `exe_name`. Everything is checked before anything moves.
fn install_package(dir: &Path, exe_name: &OsStr, archive: &Path) -> anyhow::Result<()> {
    let staging = dir.join(STAGING_DIR);
    let unpacked = staging.join("unpacked");
    extract(archive, &unpacked)?;
    let root = package_root(&unpacked)?;
    if !root.join(exe_name).is_file() {
        bail!("the package lacks `{}`", exe_name.to_string_lossy());
    }
    // From here on the update is finished at the next start if it is interrupted.
    fs::rename(&root, staging.join(PENDING_DIR)).context("cannot make the update ready")?;
    apply_pending(dir, exe_name)?;
    Ok(())
}

/// Puts what is pending in place in the game folder `dir`, and what it takes the place of
/// aside. A failure part-way puts everything back. True if that was all of an update, or
/// the rest of it, with the executable `exe_name` in it.
fn apply_pending(dir: &Path, exe_name: &OsStr) -> anyhow::Result<bool> {
    let staging = dir.join(STAGING_DIR);
    let pending = staging.join(PENDING_DIR);
    if !pending.is_dir() {
        return Ok(false);
    }
    // (What an interrupted update moved aside is not mixed with what this one does.)
    let previous = (0..)
        .map(|number| staging.join(format!("{PREVIOUS_DIR}{number}")))
        .find(|dir| !dir.exists())
        .context("no name is left")?;
    fs::create_dir(&previous).context("cannot make room for the old files")?;

    let mut names: Vec<OsString> = fs::read_dir(&pending)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<Result<_, _>>()?;
    // The executable last: as long as the old one starts, the update is not done.
    names.sort_by_key(|name| name == exe_name);
    let has_exe = names.last().is_some_and(|name| name == exe_name);
    for (done, name) in names.iter().enumerate() {
        if let Err(error) = swap(&dir.join(name), &pending.join(name), &previous.join(name)) {
            for name in names[..done].iter().rev() {
                let (installed, old) = (dir.join(name), previous.join(name));
                let _ = fs::rename(&installed, pending.join(name));
                let _ = fs::rename(old, installed);
            }
            return Err(error)
                .with_context(|| format!("cannot replace `{}`", name.to_string_lossy()));
        }
    }
    fs::remove_dir(&pending).context("cannot remove the update's folder")?;
    Ok(has_exe)
}

/// Moves `installed`, if it is there, to `old` and `new` into its place, or nothing.
fn swap(installed: &Path, new: &Path, old: &Path) -> std::io::Result<()> {
    let had = installed.exists();
    if had {
        fs::rename(installed, old)?;
    }
    fs::rename(new, installed).inspect_err(|_| {
        if had {
            let _ = fs::rename(old, installed);
        }
    })
}

/// Finishes an update that was interrupted while the files were replaced, and removes what
/// updates left behind. To be called first of all as the game starts. True if the
/// executable was replaced: then this is the old one, and the game must [`restart`].
pub fn finish_previous_update() -> bool {
    let place = executable().and_then(|exe| exe.parent().zip(exe.file_name()));
    place.is_some_and(|(dir, exe_name)| finish_update(dir, exe_name))
}

fn finish_update(dir: &Path, exe_name: &OsStr) -> bool {
    let staging = dir.join(STAGING_DIR);
    let replaced = match apply_pending(dir, exe_name) {
        Ok(replaced) => replaced,
        Err(error) => {
            // It is tried again at the next start.
            tracing::error!("an interrupted update cannot be finished: {error:#}");
            return false;
        }
    };
    if replaced {
        tracing::info!("an interrupted update is finished");
    }
    // What is still in use (the game that just restarted may not be gone yet) stays until
    // the next start.
    let _ = fs::remove_dir_all(staging);
    if dir.join(ASSETS_DIR).is_dir() {
        let old = |name: &OsStr| {
            let mut name = name.to_os_string();
            name.push(OLD_SUFFIX);
            dir.join(name)
        };
        let _ = fs::remove_file(old(exe_name));
        let _ = fs::remove_dir_all(old(OsStr::new(ASSETS_DIR)));
    }
    replaced
}

/// Starts the (updated) executable; the caller then exits.
pub fn restart() -> anyhow::Result<()> {
    let exe = executable().context("cannot locate the executable")?;
    let mut command = Command::new(exe);
    if let Some(dir) = exe.parent() {
        command.current_dir(dir);
    }
    command.spawn().context("cannot start the updated game")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "disciples2rust-update-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn asset(name: &str) -> AssetJson {
        AssetJson {
            name: name.to_owned(),
            browser_download_url: format!("https://example.invalid/{name}"),
            size: 10,
        }
    }

    #[test]
    fn versions_parse_and_compare_numerically() {
        let v = |text| Version::parse(text).unwrap();
        assert_eq!(v("v1.2.3"), v("1.2.3"));
        assert!(v("v0.10.0") > v("v0.9.9"), "numeric, not text order");
        assert!(v("v1.0.0") > v("v0.99.99"));
        assert_eq!(v("v2.0.1-beta+7"), v("2.0.1"));
        assert_eq!(v("v1.2.3").to_string(), "1.2.3");
        assert!(release_page(v("v1.2.3")).ends_with("/Disciples2Rust/releases/tag/v1.2.3"));
        assert_eq!(Version::parse("v1.2"), None);
        assert_eq!(Version::parse("v1.2.3.4"), None);
        assert_eq!(Version::parse("latest"), None);
        assert_eq!(Version::current(), v(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn release_picks_this_platforms_package_and_checksum() {
        let target = "x86_64-pc-windows-msvc";
        let name = format!("Disciples2Rust-v0.2.0-{target}{PACKAGE_EXTENSION}");
        let json = ReleaseJson {
            tag_name: "v0.2.0".to_owned(),
            assets: vec![
                asset(&format!(
                    "Disciples2Rust-v0.2.0-other-target{PACKAGE_EXTENSION}"
                )),
                asset(&name),
                asset(&format!("{name}.sha256")),
            ],
        };
        let release = parse_release(json, target).unwrap();
        assert_eq!(release.version, Version::parse("0.2.0").unwrap());
        let package = release.package.unwrap();
        assert_eq!(package.name, name);
        assert!(package.checksum_url.ends_with(".sha256"));
    }

    #[test]
    fn release_without_a_package_or_checksum_is_not_installable() {
        let target = "x86_64-unknown-linux-gnu";
        let name = format!("Disciples2Rust-v0.2.0-{target}{PACKAGE_EXTENSION}");
        let no_checksum = ReleaseJson {
            tag_name: "v0.2.0".to_owned(),
            assets: vec![asset(&name)],
        };
        assert_eq!(parse_release(no_checksum, target).unwrap().package, None);
        let other_platform = ReleaseJson {
            tag_name: "v0.2.0".to_owned(),
            assets: Vec::new(),
        };
        assert_eq!(parse_release(other_platform, target).unwrap().package, None);
        let bad_tag = ReleaseJson {
            tag_name: "nightly".to_owned(),
            assets: Vec::new(),
        };
        assert_eq!(parse_release(bad_tag, target), None);
    }

    #[test]
    fn checksums_must_match() {
        let dir = temp_dir("checksum");
        let file = dir.join("package");
        fs::write(&file, b"abc").unwrap();
        // SHA-256 of "abc".
        let hex = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        verify_checksum(&file, &format!("{hex}  package\n")).unwrap();
        verify_checksum(&file, &hex.to_ascii_uppercase()).unwrap();
        assert!(verify_checksum(&file, &format!("{}0  package", &hex[..63])).is_err());
        assert!(verify_checksum(&file, "  \n").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    const GAME: &str = "game.exe";

    /// Every file under `dir`, its path (parted by `/`) and text.
    fn tree(dir: &Path) -> Vec<(String, String)> {
        fn walk(dir: &Path, at: &str, files: &mut Vec<(String, String)>) {
            for entry in fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let path = format!("{at}{}", entry.file_name().to_string_lossy());
                if entry.path().is_dir() {
                    walk(&entry.path(), &format!("{path}/"), files);
                } else {
                    files.push((path, fs::read_to_string(entry.path()).unwrap()));
                }
            }
        }
        let mut files = Vec::new();
        walk(dir, "", &mut files);
        files.sort();
        files
    }

    fn files(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        let owned = |&(path, text): &(&str, &str)| (path.to_owned(), text.to_owned());
        expected.iter().map(owned).collect()
    }

    /// An installed game of the version before, with a file of the player's own.
    fn old_game(name: &str) -> PathBuf {
        let dir = temp_dir(name);
        write(&dir.join(GAME), "old exe");
        write(&dir.join("assets/a.txt"), "old asset");
        write(&dir.join("assets/gone.txt"), "gone");
        write(&dir.join("notes.txt"), "mine");
        dir
    }

    #[test]
    fn a_package_replaces_what_is_in_it_and_nothing_else() {
        let dir = old_game("install");
        fs::create_dir_all(dir.join(STAGING_DIR)).unwrap();
        let archive = dir.join(STAGING_DIR).join("package");
        write_test_package(&archive);
        install_package(&dir, OsStr::new(GAME), &archive).unwrap();
        assert!(!finish_update(&dir, OsStr::new(GAME)), "nothing was left");
        let expected = [
            ("assets/a.txt", "asset"),
            (GAME, "exe"),
            ("notes.txt", "mine"),
        ];
        assert_eq!(tree(&dir), files(&expected));
        assert!(!dir.join(STAGING_DIR).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_interrupted_update_is_finished_at_the_next_start() {
        // The assets were being replaced: the old ones are aside, the new ones wait.
        let dir = old_game("interrupted");
        let staging = dir.join(STAGING_DIR);
        fs::create_dir_all(staging.join("previous0")).unwrap();
        fs::rename(dir.join(ASSETS_DIR), staging.join("previous0/assets")).unwrap();
        write(&staging.join("pending/assets/a.txt"), "new asset");
        write(&staging.join("pending").join(GAME), "new exe");
        assert!(finish_update(&dir, OsStr::new(GAME)), "to be restarted");
        let expected = [
            ("assets/a.txt", "new asset"),
            (GAME, "new exe"),
            ("notes.txt", "mine"),
        ];
        assert_eq!(tree(&dir), files(&expected));
        assert!(!finish_update(&dir, OsStr::new(GAME)), "only once");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_update_that_fails_part_way_changes_nothing() {
        let dir = old_game("rollback");
        let before = tree(&dir);
        let staging = dir.join(STAGING_DIR);
        write(&staging.join("pending/assets/a.txt"), "new asset");
        write(&staging.join("pending").join(GAME), "new exe");
        // Nothing is there to come in its place.
        let gone = swap(
            &dir.join(GAME),
            &staging.join("pending/nothing"),
            &staging.join("old.exe"),
        );
        assert!(gone.is_err());
        assert_eq!(fs::read_to_string(dir.join(GAME)).unwrap(), "old exe");
        #[cfg(windows)]
        {
            // A file held open keeps its folder in place.
            use std::os::windows::fs::OpenOptionsExt;
            let held = fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(dir.join(GAME))
                .unwrap();
            assert!(apply_pending(&dir, OsStr::new(GAME)).is_err());
            drop(held);
        }
        fs::remove_dir_all(&staging).unwrap();
        assert_eq!(tree(&dir), before);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_incomplete_package_changes_nothing() {
        let dir = old_game("incomplete");
        fs::create_dir_all(dir.join(STAGING_DIR)).unwrap();
        let archive = dir.join(STAGING_DIR).join("package");
        write_test_package(&archive);
        let other = OsStr::new("another.exe");
        assert!(install_package(&dir, other, &archive).is_err());
        assert!(!finish_update(&dir, other));
        assert_eq!(fs::read_to_string(dir.join(GAME)).unwrap(), "old exe");
        assert_eq!(
            fs::read_to_string(dir.join("assets/a.txt")).unwrap(),
            "old asset"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_the_updater_before_left_is_removed() {
        let dir = old_game("leftovers");
        let before = tree(&dir);
        write(&dir.join("game.exe.old"), "older exe");
        write(&dir.join("assets.old/a.txt"), "older asset");
        assert!(!finish_update(&dir, OsStr::new(GAME)));
        assert_eq!(tree(&dir), before);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_download_can_be_canceled_but_the_installing_not() {
        let version = Version::current();
        let downloading = |progress| UpdateState::Downloading { version, progress };
        let updater = Updater::at(downloading(0.0));
        let mut received = Vec::new();
        let shares = Mutex::new(Vec::new());
        // Two chunks of three come before it is canceled.
        let canceled = copy(&[7; 3 * 65536][..], &mut received, 3 * 65536, |share| {
            shares.lock().unwrap().push(share);
            if share > 0.5 {
                updater.dismiss();
            }
            go_on(&updater.state, downloading(share))
        });
        assert!(canceled.is_err());
        assert_eq!(received.len(), 2 * 65536);
        assert_eq!(*shares.lock().unwrap(), [1.0 / 3.0, 2.0 / 3.0]);
        assert_eq!(updater.state(), UpdateState::Idle);
        assert!(!go_on(&updater.state, UpdateState::Failed { version }));
        assert_eq!(updater.state(), UpdateState::Idle, "no failure to tell of");

        let updater = Updater::at(UpdateState::Installing { version });
        updater.dismiss();
        assert_eq!(updater.state(), UpdateState::Installing { version });
        assert!(go_on(&updater.state, UpdateState::Installed { version }));
    }

    #[test]
    fn package_root_is_the_single_top_level_folder() {
        let dir = temp_dir("root");
        write(&dir.join("Pkg/assets/a.txt"), "x");
        write(&dir.join("Pkg/game.exe"), "x");
        assert_eq!(package_root(&dir).unwrap(), dir.join("Pkg"));
        let flat = temp_dir("root-flat");
        write(&flat.join("assets/a.txt"), "x");
        assert_eq!(package_root(&flat).unwrap(), flat);
        let empty = temp_dir("root-empty");
        assert!(package_root(&empty).is_err());
        for d in [dir, flat, empty] {
            let _ = fs::remove_dir_all(d);
        }
    }

    /// Builds a package the way the release workflow does and unpacks it.
    #[test]
    fn packages_unpack_with_their_top_level_folder() {
        let dir = temp_dir("extract");
        let archive = dir.join(format!("pkg{PACKAGE_EXTENSION}"));
        write_test_package(&archive);
        let unpacked = dir.join("unpacked");
        extract(&archive, &unpacked).unwrap();
        let root = package_root(&unpacked).unwrap();
        assert_eq!(fs::read_to_string(root.join("game.exe")).unwrap(), "exe");
        assert_eq!(
            fs::read_to_string(root.join("assets/a.txt")).unwrap(),
            "asset"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    fn write_test_package(path: &Path) {
        use zip::write::SimpleFileOptions;
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        let options = SimpleFileOptions::default();
        zip.add_directory("Pkg/assets/", options).unwrap();
        zip.start_file("Pkg/game.exe", options).unwrap();
        zip.write_all(b"exe").unwrap();
        zip.start_file("Pkg/assets/a.txt", options).unwrap();
        zip.write_all(b"asset").unwrap();
        zip.finish().unwrap();
    }

    #[cfg(not(windows))]
    fn write_test_package(path: &Path) {
        let encoder = flate2::write::GzEncoder::new(
            File::create(path).unwrap(),
            flate2::Compression::default(),
        );
        let mut tar = tar::Builder::new(encoder);
        for (name, data) in [
            ("Pkg/game.exe", &b"exe"[..]),
            ("Pkg/assets/a.txt", &b"asset"[..]),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            tar.append_data(&mut header, name, data).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
    }
}
