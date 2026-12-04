//! The launch-time update check (story 80): asks GitHub Releases, through
//! the Tauri updater, whether a newer iskillo exists. Only the release
//! manifest is fetched, nothing about the user is sent, it's skipped when
//! Settings say so (or can't be read: it fails closed), and any failure (no
//! release yet, offline) stays quiet.
//! iskillo never installs an update by itself.
//!
//! The same setting decides whether Item Updates (#49: Skills from `npx
//! skills`, Claude Code Plugins) are checked at launch
//! ([`check_items_on_launch`]). That check runs in the background and tells
//! the UI with [`ITEM_UPDATES_CHANGED`]; the UI can also ask for one at any
//! time. Neither ever applies an Update.

use iskillo_core::{Iskillo, ItemUpdates};
use serde::Serialize;
use std::sync::Mutex;

/// Where newer versions of iskillo are announced.
pub trait UpdateFeed: Send + Sync {
    /// The newer version on offer, `None` if this one is the newest, or why
    /// the feed couldn't be read.
    fn newer_version(&self) -> Result<Option<String>, String>;
}

/// What the launch-time check found, for the Settings page and About.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum UpdateStatus {
    /// Still asking, or not asked yet.
    Checking,
    /// Switched off in Settings, so nothing was asked.
    Off,
    UpToDate,
    Available {
        version: String,
    },
    /// Couldn't find out (no release yet, offline). Not an error to show.
    Unknown,
}

/// The update check's result, shared between the launch task and commands.
#[derive(Debug)]
pub struct Updates {
    status: Mutex<UpdateStatus>,
}

impl Default for Updates {
    fn default() -> Self {
        Updates {
            status: Mutex::new(UpdateStatus::Checking),
        }
    }
}

impl Updates {
    pub fn status(&self) -> UpdateStatus {
        self.status.lock().expect("not poisoned").clone()
    }

    /// Runs the launch-time check: asks `feed` only if the saved settings
    /// leave the check on. Fails closed: when the settings file can't be
    /// read (or the core couldn't open), what the user chose isn't known, so
    /// nothing is asked and the status is `Unknown`. Blocks until the feed
    /// answers; call it off the UI thread.
    pub fn check_on_launch(&self, iskillo: Option<&Iskillo>, feed: &dyn UpdateFeed) {
        let loaded = iskillo.map(Iskillo::settings);
        let status = if loaded.as_ref().is_none_or(|l| l.problem.is_some()) {
            UpdateStatus::Unknown
        } else if !loaded.is_some_and(|l| l.settings.check_for_updates) {
            UpdateStatus::Off
        } else {
            match feed.newer_version() {
                Ok(Some(version)) => UpdateStatus::Available { version },
                Ok(None) => UpdateStatus::UpToDate,
                Err(_) => UpdateStatus::Unknown,
            }
        };
        *self.status.lock().expect("not poisoned") = status;
    }
}

/// The real feed: the Tauri updater reading `latest.json` from GitHub
/// Releases (see `plugins.updater` in `tauri.conf.json`). The address has no
/// version or platform in it; the request carries the updater's user agent,
/// `Accept: application/json` and `DNT: 1`, and nothing about the user.
pub struct GitHubReleases<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
}

impl<R: tauri::Runtime> GitHubReleases<R> {
    pub fn new(app: tauri::AppHandle<R>) -> Self {
        GitHubReleases { app }
    }
}

impl<R: tauri::Runtime> UpdateFeed for GitHubReleases<R> {
    fn newer_version(&self) -> Result<Option<String>, String> {
        use tauri_plugin_updater::UpdaterExt;
        let updater = self
            .app
            .updater_builder()
            .header("DNT", "1")
            .and_then(|builder| builder.build())
            .map_err(|e| e.to_string())?;
        tauri::async_runtime::block_on(updater.check())
            .map(|update| update.map(|u| u.version))
            .map_err(|e| e.to_string())
    }
}

/// Emitted when an Item Update check finished and kept new results, so the
/// UI reads them again (`item_updates`).
pub const ITEM_UPDATES_CHANGED: &str = "item-updates-changed";

/// The launch-time Item Update check: asks each installed Item's Source only
/// if the saved settings can be read and leave update checks on (it fails
/// closed), and the last check is older than
/// [`iskillo_core::ITEM_UPDATES_INTERVAL`] (GitHub's hourly limit is shared
/// with the Safety Check), and keeps the results. `None` when it didn't run
/// or the results couldn't be kept. Blocks on the network; call it off the
/// UI thread.
pub fn check_items_on_launch(iskillo: &Iskillo) -> Option<ItemUpdates> {
    let loaded = iskillo.settings();
    if loaded.problem.is_some() || !loaded.settings.check_for_updates || !iskillo.item_updates_due()
    {
        return None;
    }
    iskillo.check_item_updates().ok()
}
