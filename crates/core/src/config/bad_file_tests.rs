//! A config.toml that does not parse is kept as config.toml.bad, so the next
//! save cannot lose what the user wrote.

use super::*;

fn bad_file(paths: &Paths) -> std::path::PathBuf {
    paths.config_file.with_extension("toml.bad")
}

#[test]
fn an_unreadable_config_is_kept_as_bad() {
    let dir = crate::archive::tests::temp_dir("config-bad");
    let paths = Paths::under(dir.clone());
    std::fs::create_dir_all(paths.config_file.parent().unwrap()).unwrap();
    let original = b"use_package_managers = false\r\nstar_asked = true\ntheme = 42\n";
    std::fs::write(&paths.config_file, original).unwrap();

    assert_eq!(Config::load(&paths), Config::default());
    assert_eq!(std::fs::read(bad_file(&paths)).unwrap(), original);
    assert_eq!(std::fs::read(&paths.config_file).unwrap(), original);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn no_config_makes_no_bad_file() {
    let dir = crate::archive::tests::temp_dir("config-none");
    let paths = Paths::under(dir.clone());
    assert_eq!(Config::load(&paths), Config::default());
    assert!(!bad_file(&paths).exists());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_good_config_loads_and_makes_no_bad_file() {
    let dir = crate::archive::tests::temp_dir("config-good");
    let paths = Paths::under(dir.clone());
    std::fs::create_dir_all(paths.config_file.parent().unwrap()).unwrap();
    std::fs::write(&paths.config_file, "theme = \"dark\"\nuse_package_managers = false\n").unwrap();
    let c = Config::load(&paths);
    assert_eq!((c.theme, c.use_package_managers), (ThemeChoice::Dark, false));
    assert!(!bad_file(&paths).exists());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn an_unreadable_config_is_noted_with_where_it_was_kept() {
    let dir = crate::archive::tests::temp_dir("config-note-bad");
    let paths = Paths::under(dir.clone());
    std::fs::create_dir_all(paths.config_file.parent().unwrap()).unwrap();
    std::fs::write(&paths.config_file, "theme = 42\n").unwrap();

    let (config, note) = Config::load_noting(&paths);
    assert_eq!(config, Config::default());
    let note = note.expect("an unreadable config must be noted");
    assert!(note.contains("could not be read"), "note: {note}");
    let kept = bad_file(&paths).display().to_string();
    assert!(note.contains(&kept), "note must say where the copy is ({kept}): {note}");
    assert_eq!(Config::load(&paths), config);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_good_or_missing_config_has_no_note() {
    let dir = crate::archive::tests::temp_dir("config-note-good");
    let paths = Paths::under(dir.clone());
    assert_eq!(Config::load_noting(&paths), (Config::default(), None));

    std::fs::create_dir_all(paths.config_file.parent().unwrap()).unwrap();
    std::fs::write(&paths.config_file, "theme = \"dark\"\n").unwrap();
    let (config, note) = Config::load_noting(&paths);
    assert_eq!((config.theme, note), (ThemeChoice::Dark, None));
    std::fs::remove_dir_all(dir).ok();
}
