//! A config.toml that could not be read is shown in the window's notice.

use super::*;

fn dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("rustyard-gui-notice-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn an_unreadable_config_is_shown_on_boot() {
    let dir = dir("bad");
    let paths = Paths::under(dir.clone());
    std::fs::create_dir_all(paths.config_file.parent().unwrap()).unwrap();
    std::fs::write(&paths.config_file, "theme = 42\n").unwrap();

    let app = Rustyard::boot_in(paths).0;
    let (msg, _) = app.notice.clone().expect("an unreadable config.toml must be shown");
    assert!(msg.contains(".bad"), "notice: {msg}");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn no_config_shows_no_config_notice() {
    let dir = dir("none");
    let app = Rustyard::boot_in(Paths::under(dir.clone())).0;
    let shown = app.notice.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert!(!shown.contains(".bad"), "notice: {shown}");
    std::fs::remove_dir_all(dir).ok();
}

/// Uninstalling while another receipt is unreadable leaves the old name
/// behind; the next start after that receipt is gone clears it.
#[test]
fn names_left_by_uninstall_are_cleared_on_boot() {
    let dir = dir("leftover");
    let paths = Paths {
        isolated: true,
        ..Paths::under(dir.clone())
    };
    let receipt = Receipt {
        id: "eza".into(),
        name: "eza".into(),
        version: "1.0.0".into(),
        method: Method::Managed {
            format: rustyard_core::assets::Format::Zip,
        },
        source: "https://example.com/eza.zip".into(),
        verification: Verification::PublisherChecksum,
        installed_at: 1,
        files: Vec::new(),
        executables: Vec::new(),
        launch: None,
        gui: false,
        replaces: vec![replace::Takeover {
            command: "ls".into(),
            mode: NameMode::Redirect,
            program: "eza".into(),
        }],
        copies: Default::default(),
        sha256: None,
    };
    receipts::save(&paths, &receipt).unwrap();
    assert_eq!(replace::sync(&paths).unwrap(), None);
    let other = paths.receipts.join("other.toml");
    std::fs::write(&other, "id = [not toml").unwrap();
    install::uninstall(&receipt, &paths, false).unwrap();
    std::fs::remove_file(&other).unwrap();
    let script = paths
        .data
        .join(if cfg!(windows) { "replace.ps1" } else { "replace.sh" });
    let left = || std::fs::read_to_string(&script).unwrap_or_default();
    assert!(left().contains("eza"), "uninstall must leave the name behind here");

    let _app = Rustyard::boot_in(paths);
    // The start work runs on its own thread.
    let deadline = Instant::now() + Duration::from_secs(20);
    while left().contains("eza") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        !left().contains("eza"),
        "`ls` still opens the removed eza after a start: {}",
        left()
    );
    std::fs::remove_dir_all(dir).ok();
}
