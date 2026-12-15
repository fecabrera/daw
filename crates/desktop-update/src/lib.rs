//! Release checks and prepared application updates shared by both desktop apps.
mod install;
mod release;

use install::{Prepared, Target};
use release::Release;
use semver::Version;
use serde::Serialize;
use std::sync::mpsc::{self, Receiver, TryRecvError};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy)]
pub enum Edition {
    Desktop,
    Native,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Package {
    Mac,
    NativeMac,
    Windows,
    Tarball,
    AppImage,
    Flatpak,
}

impl Package {
    fn asset_name(self, tag: &str) -> String {
        match self {
            Self::Mac => format!("SoundDesk-{tag}-macos-arm64.dmg"),
            Self::NativeMac => format!("SoundDesk-Native-{tag}-macos-arm64.dmg"),
            Self::Windows => format!("SoundDesk-{tag}-windows-x86_64.zip"),
            Self::Tarball => format!("SoundDesk-{tag}-linux-x86_64.tar.gz"),
            Self::AppImage => format!("SoundDesk-{tag}-linux-x86_64.AppImage"),
            Self::Flatpak => format!("SoundDesk-{tag}-linux-x86_64.flatpak"),
        }
    }

    fn bundle_id(self) -> &'static str {
        if self == Self::NativeMac {
            "com.sounddesk.timeline-preview"
        } else {
            "dev.daw.prototype"
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Status {
    pub message: String,
    pub busy: bool,
    pub available: bool,
    pub ready: bool,
    pub can_install: bool,
    pub failed: bool,
    pub restart_pending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadMode {
    Only,
    Install,
    Automatic,
}

enum Job {
    Found(Target, Option<Release>, bool),
    Prepared(Prepared, DownloadMode),
}

pub struct Updater {
    edition: Edition,
    version: Version,
    target: Option<Target>,
    release: Option<Release>,
    prepared: Option<Prepared>,
    prepared_mode: Option<DownloadMode>,
    worker: Option<Receiver<Result<Job>>>,
    checked: bool,
    status: Status,
}

impl Updater {
    pub fn new(edition: Edition, version: &str) -> Self {
        let version = Version::parse(version).expect("The embedded app version is SemVer");
        Self {
            edition,
            target: None,
            version,
            release: None,
            prepared: None,
            prepared_mode: None,
            worker: None,
            checked: false,
            status: Status::default(),
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn check(&mut self) {
        self.check_for_updates(false);
    }

    fn check_for_updates(&mut self, download_automatically: bool) {
        if self.worker.is_some() || self.prepared.is_some() {
            return;
        }
        self.checked = true;
        self.release = None;
        let edition = self.edition;
        let version = self.version.clone();
        self.start("Checking for updates…", move || {
            let target = Target::current(edition, &version)?;
            let release = release::check(&version, target.package)?;
            Ok(Job::Found(target, release, download_automatically))
        });
    }

    pub fn download(&mut self, mode: DownloadMode) {
        if self.worker.is_some() || self.prepared.is_some() {
            return;
        }
        let (Some(release), Some(target)) = (self.release.clone(), self.target.clone()) else {
            return;
        };
        let current = self.version.clone();
        let message = format!("Downloading SoundDesk {}…", release.version);
        self.start(&message, move || {
            target
                .prepare(&release, &current)
                .map(|prepared| Job::Prepared(prepared, mode))
        });
    }

    pub fn poll(&mut self, automatic: bool) {
        if automatic && !self.checked {
            self.check_for_updates(true);
        }
        let Some(worker) = &self.worker else {
            return;
        };
        let result = match worker.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("The update worker stopped unexpectedly.".into())
            }
        };
        self.worker = None;
        match result {
            Ok(Job::Found(target, Some(release), download_automatically)) => {
                self.status = Status {
                    message: format!("SoundDesk {} is available.", release.version),
                    available: true,
                    ..Status::default()
                };
                self.release = Some(release);
                self.target = Some(target);
                if automatic && download_automatically {
                    self.download(DownloadMode::Automatic);
                }
            }
            Ok(Job::Found(_, None, _)) => {
                self.status = Status {
                    message: "SoundDesk is up to date.".into(),
                    ..Status::default()
                };
            }
            Ok(Job::Prepared(prepared, mode)) => self.complete_download(prepared, mode),
            Err(error) => self.fail(error),
        }
    }

    fn complete_download(&mut self, prepared: Prepared, mode: DownloadMode) {
        let can_install = prepared.can_install();
        self.status = Status {
            message: "Update ready.".into(),
            ready: true,
            can_install,
            restart_pending: can_install && mode == DownloadMode::Install,
            ..Status::default()
        };
        self.prepared = Some(prepared);
        self.prepared_mode = Some(mode);
        if mode == DownloadMode::Install && !can_install {
            self.open_package();
        }
    }

    pub fn take_restart_request(&mut self) -> bool {
        std::mem::take(&mut self.status.restart_pending)
    }

    pub fn open_package(&mut self) {
        if let Some(prepared) = self.prepared.take_if(|prepared| !prepared.can_install()) {
            match prepared.open_package() {
                Ok(path) => {
                    self.status = Status {
                        message: format!("Verified update package saved at {}", path.display()),
                        ..Status::default()
                    }
                }
                Err(error) => self.fail(error),
            }
        }
    }

    /// Call only after the app has accepted the normal close or restart request.
    pub fn install_after_exit(&mut self, restart: bool) -> Result<()> {
        if !restart && self.prepared_mode != Some(DownloadMode::Automatic) {
            return Ok(());
        }
        if let Some(prepared) = self.prepared.take_if(|prepared| prepared.can_install()) {
            if let Err(error) = prepared.after_exit(restart) {
                self.fail(error.clone());
                return Err(error);
            }
        } else if restart {
            return Err("Download the update before installing it.".into());
        }
        Ok(())
    }

    fn start(&mut self, message: &str, work: impl FnOnce() -> Result<Job> + Send + 'static) {
        let (sender, receiver) = mpsc::channel();
        match std::thread::Builder::new()
            .name("SoundDesk update".into())
            .spawn(move || {
                let _ = sender.send(work());
            }) {
            Ok(_) => {
                self.worker = Some(receiver);
                self.status = Status {
                    message: message.into(),
                    busy: true,
                    ..Status::default()
                };
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    fn fail(&mut self, message: String) {
        self.status = Status {
            message,
            available: self.release.is_some(),
            failed: true,
            ..Status::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_only_waits_for_install_and_skips_automatic_install_on_quit() {
        let mut updater = Updater::new(Edition::Desktop, "0.1.5");
        updater.complete_download(Prepared::installable_fixture(), DownloadMode::Only);
        assert_eq!(updater.status().message, "Update ready.");
        assert!(updater.status().ready && updater.status().can_install);
        assert!(!updater.take_restart_request());
        updater.install_after_exit(false).unwrap();
        assert!(updater.prepared.is_some());
    }

    #[test]
    fn download_and_install_requests_a_single_guarded_restart() {
        let mut updater = Updater::new(Edition::Desktop, "0.1.5");
        updater.complete_download(Prepared::installable_fixture(), DownloadMode::Install);
        assert!(updater.take_restart_request());
        assert!(!updater.take_restart_request());
        assert!(updater.status().ready);
    }
}
