use crate::{
    Edition, Package, Result,
    release::{self, Release},
};
use semver::Version;
use std::{
    env, fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;

#[derive(Clone)]
pub(crate) struct Target {
    pub package: Package,
    destination: Option<PathBuf>,
    launcher: &'static str,
}

impl Target {
    pub fn current(edition: Edition, version: &Version) -> Result<Self> {
        let executable = env::current_exe().map_err(|error| error.to_string())?;
        // PowerShell's file provider expects the usual Windows namespace.
        let executable = if cfg!(windows) {
            executable
        } else {
            executable
                .canonicalize()
                .map_err(|error| error.to_string())?
        };
        let portable = |root: Option<&Path>| {
            root.filter(|root| {
                root.join("source-manifest.json").is_file() && version_at(root, version)
            })
            .map(Path::to_owned)
        };
        match (env::consts::OS, env::consts::ARCH) {
            ("macos", "aarch64") => {
                let package = match edition {
                    Edition::Desktop => Package::Mac,
                    Edition::Native => Package::NativeMac,
                };
                let destination = executable
                    .ancestors()
                    .nth(3)
                    .filter(|root| {
                        root.extension().is_some_and(|extension| extension == "app")
                            && bundle_id(root).as_deref() == Some(package.bundle_id())
                            && version_at(&root.join("Contents/Resources"), version)
                    })
                    .map(Path::to_owned);
                Ok(Self {
                    package,
                    destination,
                    launcher: "",
                })
            }
            ("windows", "x86_64") => {
                let launcher = "SoundDesk.exe";
                let destination = portable(
                    executable
                        .parent()
                        .filter(|_| executable.ends_with(launcher)),
                );
                Ok(Self {
                    package: Package::Windows,
                    destination,
                    launcher,
                })
            }
            ("linux", "x86_64") => {
                if Path::new("/.flatpak-info").exists() {
                    return Ok(Self {
                        package: Package::Flatpak,
                        destination: None,
                        launcher: "",
                    });
                }
                if let Some(path) = env::var_os("APPIMAGE").map(PathBuf::from) {
                    let destination = path.canonicalize().ok().filter(|path| is_appimage(path));
                    return Ok(Self {
                        package: Package::AppImage,
                        destination,
                        launcher: "",
                    });
                }
                let parent = executable
                    .parent()
                    .filter(|_| executable.ends_with("sounddesk"));
                let root = parent.and_then(|parent| {
                    if parent.ends_with("libexec") {
                        parent.parent()
                    } else {
                        Some(parent)
                    }
                });
                Ok(Self {
                    package: Package::Tarball,
                    destination: portable(root),
                    launcher: "sounddesk",
                })
            }
            _ => {
                Err("SoundDesk does not publish updates for this platform and architecture.".into())
            }
        }
    }

    pub fn prepare(&self, release: &Release, current: &Version) -> Result<Prepared> {
        let mut verified = release::download(release)?;
        let builder = || {
            let mut builder = tempfile::Builder::new();
            builder.prefix(".sounddesk-update-");
            builder
        };
        let local_stage = self.destination.as_deref().and_then(|path| {
            let directory = match self.package {
                Package::Windows | Package::Tarball => Some(path),
                _ => path.parent(),
            }?;
            builder().tempdir_in(directory).ok()
        });
        let (work, destination) = match local_stage {
            Some(work) => (work, self.destination.clone()),
            None if self.package == Package::Flatpak => {
                // A sandbox-private temporary directory is inaccessible to the system installer.
                let home = env::var_os("HOME")
                    .ok_or("Could not find your home folder for the Flatpak download.")?;
                let downloads = PathBuf::from(home).join("Downloads");
                fs::create_dir_all(&downloads).map_err(|error| error.to_string())?;
                let work = tempfile::Builder::new()
                    .prefix("SoundDesk-update-")
                    .tempdir_in(downloads)
                    .map_err(|error| error.to_string())?;
                (work, None)
            }
            None => (
                builder().tempdir().map_err(|error| error.to_string())?,
                None,
            ),
        };
        let archive = work.path().join(&release.file);
        let mut file = fs::File::create_new(&archive).map_err(|error| error.to_string())?;
        std::io::copy(&mut verified, &mut file).map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        drop(file);
        drop(verified);
        if destination.is_some() {
            match self.package {
                Package::Mac | Package::NativeMac => {
                    prepare_mac(work.path(), &archive, self.package, &release.version)?
                }
                Package::Windows | Package::Tarball => {
                    prepare_portable(work.path(), &archive, self.launcher, &release.version)?
                }
                Package::AppImage => prepare_appimage(work.path(), &archive)?,
                Package::Flatpak => unreachable!("Flatpak does not expose a writable installation"),
            }
        }
        Ok(Prepared {
            work,
            archive,
            destination,
            package: self.package,
            launcher: self.launcher,
            current: current.to_string(),
        })
    }
}

pub(crate) struct Prepared {
    work: TempDir,
    archive: PathBuf,
    destination: Option<PathBuf>,
    package: Package,
    launcher: &'static str,
    current: String,
}

impl Prepared {
    #[cfg(test)]
    pub(crate) fn installable_fixture() -> Self {
        let work = tempfile::tempdir().unwrap();
        Self {
            archive: work.path().join("fixture.zip"),
            destination: Some(work.path().join("installation")),
            work,
            package: Package::Windows,
            launcher: "SoundDesk.exe",
            current: "0.1.5".into(),
        }
    }

    pub fn can_install(&self) -> bool {
        self.destination.is_some()
    }

    pub fn open_package(self) -> Result<PathBuf> {
        let mut command = match env::consts::OS {
            "macos" => Command::new("/usr/bin/open"),
            "windows" => Command::new("explorer.exe"),
            _ => Command::new("xdg-open"),
        };
        // Use the system file handler and retain the verified download after this app exits.
        let path_to_open = match self.package {
            Package::Mac | Package::NativeMac | Package::Flatpak => &self.archive,
            _ => self.work.path(),
        };
        command
            .arg(path_to_open)
            .spawn()
            .map_err(|error| error.to_string())?;
        let _ = self.work.keep();
        Ok(self.archive)
    }

    pub fn after_exit(self, restart: bool) -> Result<()> {
        let destination = self
            .destination
            .as_deref()
            .ok_or("This package uses its system installer.")?;
        let work = self.work.path();
        let mut command = if self.package == Package::Windows {
            let mut command =
                Command::new(windows_system_path("WindowsPowerShell/v1.0/powershell.exe"));
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x08000000;
                command.creation_flags(CREATE_NO_WINDOW);
            }
            command.args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("install.ps1"),
            ]);
            command
        } else {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", include_str!("install.sh")]);
            command
        };
        let mode = match self.package {
            Package::Mac | Package::NativeMac => "bundle",
            Package::AppImage => "image",
            _ => "portable",
        };
        let log = fs::File::create(work.join("install.log")).map_err(|error| error.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        command
            .env("SOUNDDESK_UPDATE_PID", std::process::id().to_string())
            .env("SOUNDDESK_UPDATE_WORK", work)
            .env("SOUNDDESK_UPDATE_TARGET", destination)
            .env("SOUNDDESK_UPDATE_MODE", mode)
            .env("SOUNDDESK_UPDATE_LAUNCHER", self.launcher)
            .env("SOUNDDESK_UPDATE_CURRENT", &self.current)
            .env(
                "SOUNDDESK_UPDATE_RESTART",
                if restart { "yes" } else { "no" },
            )
            .current_dir(work)
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(|error| error.to_string())?)
            .stderr(log)
            .spawn()
            .map_err(|error| format!("Could not start the update installer. {error}"))?;
        let _ = self.work.keep();
        Ok(())
    }
}

fn version_at(root: &Path, version: &Version) -> bool {
    fs::read_to_string(root.join("VERSION.txt"))
        .is_ok_and(|text| text.trim() == version.to_string())
}

fn windows_system_path(program: &str) -> PathBuf {
    env::var_os("SystemRoot")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("System32")
        .join(program)
}

fn run(command: &mut Command, action: &str) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command
        .output()
        .map_err(|error| format!("{action}. {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "{action}. {}",
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

fn prepare_mac(work: &Path, archive: &Path, package: Package, version: &Version) -> Result<()> {
    let mount = work.join("volume");
    fs::create_dir(&mount).map_err(|error| error.to_string())?;
    run(
        Command::new("/usr/bin/hdiutil")
            .args([
                "attach",
                "-readonly",
                "-nobrowse",
                "-noautoopen",
                "-mountpoint",
            ])
            .arg(&mount)
            .arg(archive),
        "Could not open the update disk image",
    )?;
    let source = mount.join(match package {
        Package::NativeMac => "SoundDesk (Native Preview).app",
        _ => "SoundDesk.app",
    });
    let replacement = work.join("replacement.app");
    let copied = run(
        Command::new("/usr/bin/ditto").arg(source).arg(&replacement),
        "Could not stage the SoundDesk app",
    );
    let detached = run(
        Command::new("/usr/bin/hdiutil").arg("detach").arg(&mount),
        "Could not eject the update disk image",
    );
    copied?;
    detached?;
    if !version_at(&replacement.join("Contents/Resources"), version)
        || bundle_id(&replacement).as_deref() != Some(package.bundle_id())
    {
        return Err("The update app has a different edition or version.".into());
    }
    run(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(replacement),
        "The update app failed its code signature check",
    )
}

fn bundle_id(bundle: &Path) -> Option<String> {
    let output = Command::new("/usr/libexec/PlistBuddy")
        .args(["-c", "Print :CFBundleIdentifier"])
        .arg(bundle.join("Contents/Info.plist"))
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn prepare_portable(work: &Path, archive: &Path, launcher: &str, version: &Version) -> Result<()> {
    let tar = if cfg!(windows) {
        windows_system_path("tar.exe")
    } else {
        PathBuf::from("/usr/bin/tar")
    };
    run(
        Command::new(tar)
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(work),
        "Could not extract the verified update package",
    )?;
    let package = work.join("SoundDesk");
    if !version_at(&package, version)
        || !package.join(launcher).is_file()
        || !package.join("source-manifest.json").is_file()
    {
        return Err("The update archive is missing the expected SoundDesk package.".into());
    }
    Ok(())
}

fn prepare_appimage(work: &Path, archive: &Path) -> Result<()> {
    if !is_appimage(archive) {
        return Err("The update package is not an AppImage.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(archive, fs::Permissions::from_mode(0o755))
            .map_err(|error| error.to_string())?;
    }
    fs::rename(archive, work.join("replacement.AppImage")).map_err(|error| error.to_string())
}

fn is_appimage(path: &Path) -> bool {
    fs::File::open(path).is_ok_and(|mut file| {
        let mut signature = [0; 3];
        file.seek(SeekFrom::Start(8)).is_ok()
            && file.read_exact(&mut signature).is_ok()
            && matches!(&signature, b"AI\x01" | b"AI\x02")
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn portable_install_replaces_package_files_and_preserves_other_files() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("SoundDesk with spaces");
        let work = target.join(".sounddesk-update-fixture");
        let replacement = work.join("SoundDesk");
        fs::create_dir_all(&replacement).unwrap();
        fs::write(target.join("VERSION.txt"), "1.2.3\n").unwrap();
        fs::write(target.join("sounddesk"), "previous application").unwrap();
        fs::write(target.join("project.json"), "user project").unwrap();
        fs::write(replacement.join("VERSION.txt"), "1.2.4\n").unwrap();
        fs::write(replacement.join("sounddesk"), "replacement application").unwrap();

        let mut command = Command::new("/bin/sh");
        command.args(["-c", include_str!("install.sh")]);
        command
            .env("SOUNDDESK_UPDATE_WORK", &work)
            .env("SOUNDDESK_UPDATE_TARGET", &target)
            .env("SOUNDDESK_UPDATE_PID", "2147483647")
            .env("SOUNDDESK_UPDATE_MODE", "portable")
            .env("SOUNDDESK_UPDATE_LAUNCHER", "sounddesk")
            .env("SOUNDDESK_UPDATE_RESTART", "no");
        assert!(
            !command
                .env("SOUNDDESK_UPDATE_CURRENT", "1.2.2")
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(
            fs::read_to_string(target.join("sounddesk")).unwrap(),
            "previous application"
        );
        assert!(
            command
                .env("SOUNDDESK_UPDATE_CURRENT", "1.2.3")
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(
            fs::read_to_string(target.join("sounddesk")).unwrap(),
            "replacement application"
        );
        assert_eq!(
            fs::read_to_string(target.join("project.json")).unwrap(),
            "user project"
        );
        assert!(!work.exists());
    }
}
