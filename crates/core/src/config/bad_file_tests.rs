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

/// Field by field, since a config that failed to load may carry a marker.
fn assert_default_settings(c: &Config) {
    let d = Config::default();
    assert_eq!(c.theme, d.theme);
    assert_eq!(c.registry_url, d.registry_url);
    assert_eq!(c.use_package_managers, d.use_package_managers);
    assert_eq!(c.install_with, d.install_with);
    assert_eq!(c.auto_update, d.auto_update);
    assert_eq!(c.start_menu_answered, d.start_menu_answered);
    assert_eq!(c.star_asked, d.star_asked);
}

/// Saving must fail, name config.toml, and leave its bytes as `original`.
fn assert_save_refused(config: &Config, paths: &Paths, original: &[u8]) {
    let saved = config.save(paths);
    assert_eq!(
        String::from_utf8_lossy(&std::fs::read(&paths.config_file).unwrap()),
        String::from_utf8_lossy(original),
        "save replaced the user's settings"
    );
    let error = saved.expect_err("save must be refused").to_string();
    let file = paths.config_file.display().to_string();
    assert!(error.contains(&file), "error must name {file}: {error}");
}

#[test]
fn a_config_that_cannot_be_opened_is_noted() {
    let dir = crate::archive::tests::temp_dir("config-unopenable");
    let paths = Paths::under(dir.clone());
    // Reading a directory fails on every platform, and not with NotFound.
    std::fs::create_dir_all(&paths.config_file).unwrap();

    let (config, note) = Config::load_noting(&paths);
    assert_default_settings(&config);
    assert!(!bad_file(&paths).exists());
    let note = note.expect("a config that cannot be opened must be noted");
    assert!(note.contains("could not be opened"), "note: {note}");
    let file = paths.config_file.display().to_string();
    assert!(note.contains(&file), "note must name {file}: {note}");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn save_is_refused_after_a_config_could_not_be_opened_even_once_it_can() {
    let dir = crate::archive::tests::temp_dir("config-unopenable-save");
    let paths = Paths::under(dir.clone());
    std::fs::create_dir_all(&paths.config_file).unwrap();
    let mut config = Config::load(&paths);
    let (mut noted, _) = Config::load_noting(&paths);

    // The lock is gone by the time the user changes a setting.
    std::fs::remove_dir(&paths.config_file).unwrap();
    let original = b"# mine\r\ntheme = \"light\"\nuse_package_managers = false\n";
    std::fs::write(&paths.config_file, original).unwrap();

    config.theme = ThemeChoice::Dark;
    assert_save_refused(&config, &paths, original);
    noted.theme = ThemeChoice::Dark;
    assert_save_refused(&noted, &paths, original);
    // The settings screen may save a copy.
    assert_save_refused(&config.clone(), &paths, original);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn save_is_refused_when_a_bad_config_could_not_be_copied() {
    let dir = crate::archive::tests::temp_dir("config-bad-no-copy");
    let paths = Paths::under(dir.clone());
    std::fs::create_dir_all(paths.config_file.parent().unwrap()).unwrap();
    let original = b"use_package_managers = false\r\ntheme = 42\n";
    std::fs::write(&paths.config_file, original).unwrap();
    // A directory in the way makes the copy fail.
    std::fs::create_dir(bad_file(&paths)).unwrap();

    let (mut config, note) = Config::load_noting(&paths);
    assert_default_settings(&config);
    assert!(note.is_some());
    config.theme = ThemeChoice::Dark;
    assert_save_refused(&config, &paths, original);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn saving_works_after_a_missing_good_or_kept_bad_config() {
    let cases = [
        ("missing", None),
        ("good", Some("theme = \"light\"\n")),
        ("kept-bad", Some("theme = 42\n")),
    ];
    for (name, text) in cases {
        let dir = crate::archive::tests::temp_dir(&format!("config-save-{name}"));
        let paths = Paths::under(dir.clone());
        std::fs::create_dir_all(paths.config_file.parent().unwrap()).unwrap();
        if let Some(text) = text {
            std::fs::write(&paths.config_file, text).unwrap();
        }
        let (mut config, _) = Config::load_noting(&paths);
        config.theme = ThemeChoice::Dark;
        config.save(&paths).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(Config::load(&paths).theme, ThemeChoice::Dark, "{name}");
        if name == "kept-bad" {
            assert_eq!(std::fs::read_to_string(bad_file(&paths)).unwrap(), text.unwrap());
        }
        std::fs::remove_dir_all(dir).ok();
    }
}
