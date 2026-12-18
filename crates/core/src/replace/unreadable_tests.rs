//! While a receipt cannot be read, `sync` must not act as if its takeovers
//! were gone: nothing generated is written or removed.

use super::*;
use crate::assets::Format;
use crate::receipts::Verification;

/// Isolated, so `sync` never touches the profiles of whoever runs the tests.
fn paths_in(tag: &str) -> (PathBuf, Paths) {
    let dir = crate::archive::tests::temp_dir(tag);
    let paths = Paths {
        isolated: true,
        ..Paths::under(dir.clone())
    };
    (dir, paths)
}

fn native(paths: &Paths) -> PathBuf {
    generated(paths, if cfg!(windows) { Family::PowerShell } else { Family::Sh })
}

fn receipt(id: &str, command: &str, mode: Mode) -> Receipt {
    let program = if cfg!(windows) { r"C:\apps\eza.exe" } else { "/apps/eza" };
    Receipt {
        id: id.into(),
        name: id.into(),
        version: "1.0.0".into(),
        method: Method::Managed { format: Format::Zip },
        source: "https://example.com/eza.zip".into(),
        verification: Verification::PublisherChecksum,
        installed_at: 1,
        files: Vec::new(),
        executables: Vec::new(),
        launch: None,
        gui: false,
        replaces: vec![Takeover {
            command: command.into(),
            mode,
            program: program.into(),
        }],
        copies: Default::default(),
        sha256: None,
    }
}

/// Saves a receipt with a takeover and syncs; returns the script's bytes.
fn synced(paths: &Paths, r: &Receipt) -> Vec<u8> {
    receipts::save(paths, r).unwrap();
    assert_eq!(sync(paths).unwrap(), None);
    let script = native(paths);
    assert!(script.exists(), "sync wrote no {}", script.display());
    fs::read(script).unwrap()
}

fn assert_left_alone(paths: &Paths, before: &[u8]) {
    let msg = sync(paths).unwrap();
    let msg = msg.expect("sync must say receipts could not be read");
    assert!(msg.contains("could not be read"), "message: {msg}");
    let script = native(paths);
    assert!(script.exists(), "sync removed {}", script.display());
    assert_eq!(fs::read(script).unwrap(), before, "sync rewrote the script");
}

#[test]
fn a_garbled_receipt_keeps_its_takeover() {
    let (dir, paths) = paths_in("replace-garbled");
    let before = synced(&paths, &receipt("eza", "ls", Mode::Redirect));
    fs::write(paths.receipts.join("eza.toml"), "id = [not toml").unwrap();
    assert_left_alone(&paths, &before);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn an_empty_receipt_from_a_torn_write_keeps_its_takeover() {
    let (dir, paths) = paths_in("replace-torn");
    let before = synced(&paths, &receipt("eza", "ls", Mode::Redirect));
    fs::write(paths.receipts.join("eza.toml"), b"").unwrap();
    assert_left_alone(&paths, &before);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn an_unreadable_other_receipt_stops_every_change() {
    let (dir, paths) = paths_in("replace-other");
    let before = synced(&paths, &receipt("eza", "ls", Mode::Redirect));
    // A change that would rewrite the script if sync went ahead.
    receipts::save(&paths, &receipt("eza", "dir", Mode::Retire)).unwrap();
    fs::write(paths.receipts.join("other.toml"), "id = [not toml").unwrap();
    assert_left_alone(&paths, &before);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn good_receipts_sync_as_before() {
    let (dir, paths) = paths_in("replace-good");
    synced(&paths, &receipt("eza", "ls", Mode::Redirect));
    receipts::save(&paths, &receipt("bat", "cat", Mode::Retire)).unwrap();
    assert_eq!(sync(&paths).unwrap(), None);
    let text = fs::read_to_string(native(&paths)).unwrap();
    assert!(text.contains("ls") && text.contains("cat"), "script: {text}");
    fs::remove_dir_all(dir).ok();
}
