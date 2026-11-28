#![cfg(unix)]

use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

struct ReleaseFixture {
    root: TempDir,
    bin_dir: PathBuf,
    install_dir: PathBuf,
    archive: PathBuf,
    checksum: PathBuf,
    curl_calls: PathBuf,
}

impl ReleaseFixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let bin_dir = root.path().join("fake-bin");
        let install_dir = root.path().join("installed");
        let staging = root.path().join("staging");
        let archive = root.path().join("release.tar.gz");
        let checksum = root.path().join("release.sha256");
        let curl_calls = root.path().join("curl-calls");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&staging).unwrap();
        fs::write(
            staging.join("promptfm"),
            "#!/bin/sh\nprintf 'PromptFM fixture\\n'\n",
        )
        .unwrap();
        let tar = Command::new("tar")
            .args(["-czf"])
            .arg(&archive)
            .args(["-C"])
            .arg(&staging)
            .arg("promptfm")
            .output()
            .unwrap();
        assert!(tar.status.success(), "{tar:?}");

        let digest = Sha256::digest(fs::read(&archive).unwrap());
        let hash = digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        fs::write(
            &checksum,
            format!("{hash}  promptfm-x86_64-unknown-linux-gnu-v0.1.0.tar.gz\n"),
        )
        .unwrap();
        write_executable(
            &bin_dir.join("curl"),
            "#!/bin/sh\nset -eu\nprintf '%s\\n' called >> \"$CURL_CALLS\"\nurl=\noutput=\nprevious=\nfor arg in \"$@\"; do\n  if [ \"$previous\" = -o ]; then output=$arg; fi\n  case $arg in https://*) url=$arg ;; esac\n  previous=$arg\ndone\ncase $url in\n  */releases/latest) printf '%s' 'https://github.com/HishamM1/promptfm/releases/tag/v0.1.0' ;;\n  *.tar.gz.sha256) cp \"$FIXTURE_CHECKSUM\" \"$output\" ;;\n  *.tar.gz) cp \"$FIXTURE_ARCHIVE\" \"$output\" ;;\n  *) exit 92 ;;\nesac\n",
        );
        write_executable(
            &bin_dir.join("uname"),
            "#!/bin/sh\ncase \"$1\" in -s) printf '%s\\n' \"$FAKE_OS\" ;; -m) printf '%s\\n' \"$FAKE_ARCH\" ;; *) exit 1 ;; esac\n",
        );
        Self {
            root,
            bin_dir,
            install_dir,
            archive,
            checksum,
            curl_calls,
        }
    }

    fn run(&self, version: Option<&str>, os: &str, architecture: &str) -> Output {
        let path = format!(
            "{}:{}",
            self.bin_dir.display(),
            std::env::var("PATH").unwrap()
        );
        let mut command = Command::new("sh");
        command
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh"))
            .env("PATH", path)
            .env("HOME", self.root.path())
            .env("PROMPTFM_INSTALL_DIR", &self.install_dir)
            .env("FAKE_OS", os)
            .env("FAKE_ARCH", architecture)
            .env("FIXTURE_ARCHIVE", &self.archive)
            .env("FIXTURE_CHECKSUM", &self.checksum)
            .env("CURL_CALLS", &self.curl_calls);
        if let Some(version) = version {
            command.env("PROMPTFM_VERSION", version);
        } else {
            command.env_remove("PROMPTFM_VERSION");
        }
        command.output().unwrap()
    }
}

fn write_executable(path: &Path, contents: &str) {
    fs::write(path, contents).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_verified_release_installs_a_working_command_in_the_chosen_directory() {
    let fixture = ReleaseFixture::new();
    let result = fixture.run(Some("v0.1.0"), "Linux", "x86_64");
    assert!(result.status.success(), "{result:?}");
    let command = Command::new(fixture.install_dir.join("promptfm"))
        .output()
        .unwrap();
    assert_eq!(command.stdout, b"PromptFM fixture\n");
}

#[test]
fn a_changed_archive_is_rejected_without_replacing_the_existing_command() {
    let fixture = ReleaseFixture::new();
    fs::create_dir_all(&fixture.install_dir).unwrap();
    let installed = fixture.install_dir.join("promptfm");
    fs::write(&installed, "previous version").unwrap();
    fs::write(&fixture.archive, "tampered archive").unwrap();

    let result = fixture.run(Some("v0.1.0"), "Linux", "x86_64");
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("checksum verification failed"));
    assert_eq!(fs::read_to_string(installed).unwrap(), "previous version");
}

#[test]
fn an_invalid_version_is_rejected_before_any_download() {
    let fixture = ReleaseFixture::new();
    let result = fixture.run(Some("v0.1.0/../../other"), "Linux", "x86_64");
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("PROMPTFM_VERSION"));
    assert!(!fixture.curl_calls.exists());
}

#[test]
fn unsupported_systems_and_architectures_are_rejected_before_download() {
    for (os, architecture) in [("FreeBSD", "x86_64"), ("Linux", "riscv64")] {
        let fixture = ReleaseFixture::new();
        let result = fixture.run(Some("v0.1.0"), os, architecture);
        assert!(!result.status.success(), "{os} {architecture}");
        assert!(!fixture.curl_calls.exists(), "{os} {architecture}");
    }
}

#[test]
fn the_latest_release_redirect_selects_the_version_to_install() {
    let fixture = ReleaseFixture::new();
    let result = fixture.run(None, "Linux", "x86_64");
    assert!(result.status.success(), "{result:?}");
    assert!(fixture.install_dir.join("promptfm").exists());
    assert_eq!(
        fs::read_to_string(&fixture.curl_calls)
            .unwrap()
            .lines()
            .count(),
        3
    );
}

#[test]
fn a_checksum_for_another_archive_cannot_replace_the_existing_command() {
    let fixture = ReleaseFixture::new();
    fs::create_dir_all(&fixture.install_dir).unwrap();
    let installed = fixture.install_dir.join("promptfm");
    fs::write(&installed, "previous version").unwrap();
    let hash = fs::read_to_string(&fixture.checksum).unwrap();
    fs::write(
        &fixture.checksum,
        hash.replace("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"),
    )
    .unwrap();

    let result = fixture.run(Some("v0.1.0"), "Linux", "x86_64");
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("unexpected archive"));
    assert_eq!(fs::read_to_string(installed).unwrap(), "previous version");
}
