//! A profile is never left empty or half written: the new text goes to a
//! temp file that replaces the real one, or, when no temp file can be made,
//! a backup is kept before writing in place.

use super::*;
use std::io::Write;

/// Every name in `dir`, sorted.
fn names_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn temp_name(file: &Path) -> String {
    format!(
        "{}.rustyard-tmp{}",
        file.file_name().unwrap().to_string_lossy(),
        std::process::id()
    )
}

fn bak_of(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".rustyard-bak");
    PathBuf::from(s)
}

#[test]
fn new_text_replaces_the_profile_and_leaves_nothing_else() {
    let dir = crate::archive::tests::temp_dir("profile-write");
    let file = dir.join("rc");
    fs::write(&file, "export A=1\nlonger old text that is cut\n").unwrap();

    write_profile(&file, b"export B=2\n").unwrap();

    assert_eq!(fs::read(&file).unwrap(), b"export B=2\n");
    assert_eq!(names_in(&dir), ["rc"]);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn a_failed_write_keeps_the_original_and_no_temp() {
    let dir = crate::archive::tests::temp_dir("profile-fail");
    let file = dir.join("rc");
    let original = b"export A=1\nalias ls='ls --color'\n";
    fs::write(&file, original).unwrap();

    let r = write_profile_with(&file, |f| {
        f.write_all(b"export B=")?;
        Err(std::io::Error::other("disk full"))
    });

    assert!(r.is_err());
    assert_eq!(fs::read(&file).unwrap(), original);
    assert_eq!(names_in(&dir), ["rc"]);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn no_temp_file_means_a_backup_first_and_it_is_kept() {
    let dir = crate::archive::tests::temp_dir("profile-bak");
    let file = dir.join("rc");
    fs::write(&file, "original\n").unwrap();
    // A directory where the temp file would go.
    fs::create_dir(dir.join(temp_name(&file))).unwrap();

    write_profile(&file, b"first\n").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"first\n");
    assert_eq!(fs::read(bak_of(&file)).unwrap(), b"original\n");

    // The backup holds the user's own text; a later write never replaces it.
    write_profile(&file, b"second\n").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"second\n");
    assert_eq!(fs::read(bak_of(&file)).unwrap(), b"original\n");
    fs::remove_dir_all(dir).ok();
}

#[cfg(unix)]
#[test]
fn a_symlinked_profile_stays_a_link_and_its_target_gets_the_line() {
    let dir = crate::archive::tests::temp_dir("profile-link");
    let home = dir.join("home");
    let dotfiles = dir.join("dotfiles");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&dotfiles).unwrap();
    let target = dotfiles.join("zshrc");
    let original = "export A=1\n";
    fs::write(&target, original).unwrap();
    let link = home.join(".zshrc");
    std::os::unix::fs::symlink(&target, &link).unwrap();

    let line = load_line(Family::Sh, &dir.join("x.sh"));
    edit_profile(&link, Some(&line)).unwrap();

    assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert_eq!(fs::read_to_string(&target).unwrap(), format!("{original}{line}\n"));
    assert_eq!(names_in(&home), [".zshrc"]);
    assert_eq!(names_in(&dotfiles), ["zshrc"]);
    fs::remove_dir_all(dir).ok();
}

#[cfg(unix)]
#[test]
fn the_profile_keeps_its_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = crate::archive::tests::temp_dir("profile-mode");
    let dotfiles = dir.join("dotfiles");
    fs::create_dir_all(&dotfiles).unwrap();
    let target = dotfiles.join("bashrc");
    fs::write(&target, "export A=1\n").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
    let link = dir.join(".bashrc");
    std::os::unix::fs::symlink(&target, &link).unwrap();

    edit_profile(&link, Some(&load_line(Family::Sh, &dir.join("x.sh")))).unwrap();

    let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "{mode:o}");
    fs::remove_dir_all(dir).ok();
}

#[cfg(windows)]
#[test]
fn a_hidden_profile_can_be_edited_and_stays_hidden() {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    let dir = crate::archive::tests::temp_dir("profile-hidden");
    let file = dir.join("profile.ps1");
    let original = "Set-PSReadLineOption -EditMode Emacs\r\n";
    fs::write(&file, original).unwrap();
    let ok = std::process::Command::new("attrib")
        .arg("+h")
        .arg(&file)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    assert_ne!(fs::metadata(&file).unwrap().file_attributes() & HIDDEN, 0);

    let line = load_line(Family::PowerShell, &dir.join("x.ps1"));
    edit_profile(&file, Some(&line)).unwrap();

    let text = fs::read_to_string(&file).unwrap();
    assert!(text.starts_with(original), "{text}");
    assert_eq!(text.matches(MARKER).count(), 1, "{text}");
    assert_ne!(fs::metadata(&file).unwrap().file_attributes() & HIDDEN, 0);
    assert_eq!(names_in(&dir), ["profile.ps1"]);
    fs::remove_dir_all(dir).ok();
}
