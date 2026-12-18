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
