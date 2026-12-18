//! Once the app is on disk, an unreadable receipt of another app is a note
//! on a finished install, never a failed one.

use super::*;
use crate::manifest::Manifest;
use crate::registry::Meta;
use crate::replace::{self, Mode, Takeover};

/// Isolated, so `sync` never touches the profiles of whoever runs the tests.
fn paths_in(tag: &str) -> (Cleanup, Paths) {
    let dir = crate::archive::tests::temp_dir(tag);
    let paths = Paths {
        isolated: true,
        ..Paths::under(dir.clone())
    };
    (Cleanup(dir), paths)
}

fn app() -> App {
    let manifest = "name = \"Tool\"\nrepository = \"https://github.com/a/tool\"\nbinaries = [\"tool\"]";
    App {
        manifest: Manifest::parse(manifest, "tool").unwrap(),
        meta: Meta::default(),
    }
}

/// `program` is what is installed; `ls` still opens `old-tool`.
fn receipt(paths: &Paths, version: &str, program: &str) -> Receipt {
    Receipt {
        id: "tool".into(),
        name: "Tool".into(),
        version: version.into(),
        method: Method::Managed { format: Format::Zip },
        source: "https://example.com/tool.zip".into(),
        verification: Verification::PublisherChecksum,
        installed_at: 1,
        files: Vec::new(),
        executables: vec![paths.bin.join(program)],
        launch: None,
        gui: false,
        replaces: vec![Takeover {
            command: "ls".into(),
            mode: Mode::Redirect,
            program: paths.bin.join("old-tool").to_string_lossy().into_owned(),
        }],
        copies: Default::default(),
        sha256: None,
    }
}

fn script(paths: &Paths) -> String {
    let name = if cfg!(windows) { "replace.ps1" } else { "replace.sh" };
    fs::read_to_string(paths.data.join(name)).unwrap_or_default()
}

/// Version 1 is installed and `ls` opens it.
fn installed_before(paths: &Paths) {
    receipts::save(paths, &receipt(paths, "1.0.0", "old-tool")).unwrap();
    assert_eq!(replace::sync(paths).unwrap(), None);
    assert!(script(paths).contains("old-tool"), "script: {}", script(paths));
}

#[test]
fn an_unreadable_other_receipt_does_not_fail_a_finished_update() {
    let (_home, paths) = paths_in("finish-unreadable");
    installed_before(&paths);
    let before = script(&paths);
    fs::write(paths.receipts.join("other.toml"), "id = [not toml").unwrap();

    let done = finish(&paths, receipt(&paths, "2.0.0", "new-tool"), &app())
        .expect("the app is on disk, so the update did not fail");

    assert_eq!(done.receipt.version, "2.0.0");
    let saved = receipts::load(&paths, "tool").unwrap();
    assert_eq!(saved.version, "2.0.0");
    assert!(
        saved.replaces[0].program.contains("new-tool"),
        "the saved takeover must follow the program: {:?}",
        saved.replaces
    );
    let note = done.note.expect("the old names were left behind, which must be said");
    assert!(note.contains("could not be read"), "note: {note}");
    assert!(note.contains("other.toml"), "note: {note}");
    assert_eq!(script(&paths), before, "nothing changes until every receipt reads");
}

#[test]
fn a_finished_update_moves_the_old_names_to_the_new_program() {
    let (_home, paths) = paths_in("finish-good");
    installed_before(&paths);

    let done = finish(&paths, receipt(&paths, "2.0.0", "new-tool"), &app()).unwrap();

    assert_eq!(done.note, None);
    assert_eq!(done.receipt.version, "2.0.0");
    assert_eq!(receipts::load(&paths, "tool").unwrap().version, "2.0.0");
    let script = script(&paths);
    assert!(
        script.contains("new-tool") && !script.contains("old-tool"),
        "script: {script}"
    );
}
