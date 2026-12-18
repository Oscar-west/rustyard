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

#[test]
fn the_note_names_the_unreadable_receipt() {
    let (dir, paths) = paths_in("replace-names");
    synced(&paths, &receipt("eza", "ls", Mode::Redirect));
    fs::write(paths.receipts.join("other.toml"), "id = [not toml").unwrap();
    let msg = sync(&paths).unwrap().expect("sync must say receipts could not be read");
    assert!(msg.contains("could not be read"), "message: {msg}");
    assert!(msg.contains("other.toml"), "the note must name the file: {msg}");
    assert!(!msg.contains("eza.toml"), "a good receipt is not unreadable: {msg}");
    fs::remove_dir_all(dir).ok();
}

#[test]
fn uninstall_with_an_unreadable_receipt_tells_the_user() {
    let (dir, paths) = paths_in("uninstall-unreadable");
    let r = receipt("eza", "ls", Mode::Redirect);
    synced(&paths, &r);
    fs::write(paths.receipts.join("other.toml"), "id = [not toml").unwrap();

    let removal = crate::install::uninstall(&r, &paths, false).unwrap();

    let message = removal.message.unwrap_or_default();
    assert!(
        message.contains("could not be read") && message.contains("other.toml"),
        "uninstall left `ls` pointing at the removed program and said nothing: {message:?}"
    );
    fs::remove_dir_all(dir).ok();
}

#[test]
fn names_left_by_uninstall_are_behind_once_every_receipt_reads() {
    let (dir, paths) = paths_in("behind-uninstall");
    let r = receipt("eza", "ls", Mode::Redirect);
    synced(&paths, &r);
    let other = paths.receipts.join("other.toml");
    fs::write(&other, "id = [not toml").unwrap();
    crate::install::uninstall(&r, &paths, false).unwrap();
    assert!(
        !behind(&paths),
        "sync would change nothing while a receipt is unreadable"
    );

    fs::remove_file(&other).unwrap();
    assert!(behind(&paths), "`ls` still opens the removed program");

    assert_eq!(sync(&paths).unwrap(), None);
    let left = fs::read_to_string(native(&paths)).unwrap_or_default();
    assert!(!left.contains("eza"), "script: {left}");
    assert!(!behind(&paths), "sync brought everything in line");
    fs::remove_dir_all(dir).ok();
}

#[test]
fn behind_is_whether_the_script_differs_from_the_receipts() {
    let (dir, paths) = paths_in("behind-normal");
    assert!(!behind(&paths), "an empty home has nothing to do");
    synced(&paths, &receipt("eza", "ls", Mode::Redirect));
    assert!(!behind(&paths), "just synced");

    receipts::save(&paths, &receipt("bat", "cat", Mode::Retire)).unwrap();
    assert!(behind(&paths), "`cat` is in a receipt but not in the script");
    assert_eq!(sync(&paths).unwrap(), None);
    assert!(!behind(&paths), "synced again");
    fs::remove_dir_all(dir).ok();
}

/// Puts a file where the receipts folder was, so it exists but cannot be
/// listed on any platform.
fn make_unlistable(paths: &Paths) {
    fs::remove_dir_all(&paths.receipts).unwrap();
    fs::write(&paths.receipts, b"not a folder").unwrap();
    let kind = fs::read_dir(&paths.receipts).unwrap_err().kind();
    assert_eq!(kind, std::io::ErrorKind::NotADirectory);
}

#[test]
fn a_receipts_folder_that_cannot_be_listed_is_unreadable() {
    let (dir, paths) = paths_in("unlistable-unreadable");
    synced(&paths, &receipt("eza", "ls", Mode::Redirect));
    make_unlistable(&paths);
    assert!(
        !receipts::unreadable(&paths).is_empty(),
        "a folder that cannot be listed looks like no receipts"
    );
    fs::remove_dir_all(dir).ok();
}

#[test]
fn a_receipts_folder_that_cannot_be_listed_keeps_every_takeover() {
    let (dir, paths) = paths_in("unlistable-sync");
    let before = synced(&paths, &receipt("eza", "ls", Mode::Redirect));
    make_unlistable(&paths);
    let msg = sync(&paths);
    let script = native(&paths);
    assert!(script.exists(), "sync removed {}", script.display());
    assert!(fs::read(script).unwrap() == before, "sync rewrote the script");
    let msg = msg.unwrap().expect("sync must say receipts could not be read");
    assert!(msg.contains("could not be read"), "message: {msg}");
    fs::remove_dir_all(dir).ok();
}

#[test]
fn a_receipts_folder_that_cannot_be_listed_is_not_behind() {
    let (dir, paths) = paths_in("unlistable-behind");
    synced(&paths, &receipt("eza", "ls", Mode::Redirect));
    make_unlistable(&paths);
    assert!(
        !behind(&paths),
        "sync would change nothing while the folder cannot be listed"
    );
    fs::remove_dir_all(dir).ok();
}

#[test]
fn a_missing_receipts_folder_has_no_unreadable_receipts() {
    let (dir, paths) = paths_in("missing-receipts");
    synced(&paths, &receipt("eza", "ls", Mode::Redirect));
    fs::remove_dir_all(&paths.receipts).unwrap();
    assert!(receipts::unreadable(&paths).is_empty());
    fs::remove_dir_all(dir).ok();
}
