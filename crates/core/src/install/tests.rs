use super::*;
use crate::manifest::Manifest;
use crate::platform::Arch;
use crate::registry::Meta;

fn app(binaries: &[&str]) -> App {
    App {
        manifest: Manifest::parse(
            &format!(
                "name = \"Tool\"\nrepository = \"https://github.com/a/tool\"\nbinaries = [{}]",
                binaries
                    .iter()
                    .map(|b| format!("\"{b}\""))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            "tool",
        )
        .unwrap(),
        meta: Meta::default(),
    }
}

fn ex(p: &str, x: bool) -> Extracted {
    Extracted {
        path: PathBuf::from(p),
        executable: x,
    }
}

#[test]
fn finds_programs() {
    let files = [
        ex("tool-1.0/doc/README.md", false),
        ex("tool-1.0/complete/tool.bash", true),
        ex("tool-1.0/tool", true),
        ex("tool-1.0/libfoo.so", true),
    ];
    assert_eq!(
        find_executables(&app(&[]), &files, Os::Linux),
        [PathBuf::from("tool-1.0/tool")]
    );
    let win = [
        ex("t/tool.exe", false),
        ex("t/uninstall.exe", false),
        ex("t/x.dll", false),
    ];
    assert_eq!(
        find_executables(&app(&[]), &win, Os::Windows),
        [PathBuf::from("t/tool.exe")]
    );
    // Named binaries win even without an executable bit.
    let named = [ex("t/rg", false), ex("t/other", true)];
    assert_eq!(
        find_executables(&app(&["rg"]), &named, Os::Linux),
        [PathBuf::from("t/rg")]
    );
}

#[test]
fn verify_checks() {
    let h = "a".repeat(64);
    let pin = Check {
        pinned: Some(h.clone()),
        ..Check::default()
    };
    assert_eq!(verify(&pin, "f", &h).unwrap(), Verification::RegistryPin);
    assert!(verify(&pin, "f", &"b".repeat(64)).is_err());
    let dig = Check {
        digest: Some(format!("sha256:{h}")),
        ..Check::default()
    };
    assert_eq!(verify(&dig, "f", &h).unwrap(), Verification::GithubDigest);
    assert!(verify(&dig, "f", &"b".repeat(64)).is_err());
    assert_eq!(verify(&Check::default(), "f", &h).unwrap(), Verification::Unverified);
}

#[test]
fn plans_from_index_without_network() {
    let mut a = app(&[]);
    a.meta.latest_version = Some("v1.2.0".into());
    a.meta.assets = vec![
        Asset {
            name: "tool-x86_64-unknown-linux-musl.tar.gz".into(),
            url: "https://github.com/a/tool/releases/download/v1.2.0/tool-x86_64-unknown-linux-musl.tar.gz".into(),
            size: 10,
            digest: Some(format!("sha256:{}", "c".repeat(64))),
        },
        Asset {
            name: "tool-x86_64-pc-windows-msvc.zip".into(),
            url: "https://github.com/a/tool/releases/download/v1.2.0/tool-x86_64-pc-windows-msvc.zip".into(),
            size: 10,
            digest: None,
        },
    ];
    let host = Host {
        platform: Platform {
            os: Os::Linux,
            arch: Arch::X86_64,
        },
        managers: vec![],
        dpkg: false,
        rpm: false,
    };
    let p = plan(&a, &host, &Config::default()).unwrap();
    assert_eq!(p.version, "v1.2.0");
    assert_eq!(p.verification, Verification::GithubDigest);
    assert!(p.is_automatic());
    let mac = Host {
        platform: Platform {
            os: Os::Macos,
            arch: Arch::Aarch64,
        },
        ..host.clone()
    };
    assert!(plan(&a, &mac, &Config::default()).is_err());
    // With Cargo available and a crate known, building from source is the fallback.
    a.meta.crate_name = Some("tool".into());
    let mac_cargo = Host {
        managers: vec![Manager::Cargo],
        ..mac
    };
    let p = plan(&a, &mac_cargo, &Config::default()).unwrap();
    assert!(matches!(
        p.action,
        Action::Package {
            manager: Manager::Cargo,
            ..
        }
    ));
    // Preferring system package managers changes nothing here: Cargo is no
    // system package manager, and Linux still gets the direct download.
    let prefer = Config {
        prefer_package_managers: true,
        ..Config::default()
    };
    assert!(matches!(
        plan(&a, &host, &prefer).unwrap().action,
        Action::Download { .. }
    ));
    assert!(matches!(
        plan(&a, &mac_cargo, &prefer).unwrap().action,
        Action::Package {
            manager: Manager::Cargo,
            ..
        }
    ));
}

/// An app with a fitting Linux x86_64 download and `extra` manifest TOML.
fn linux_app(extra: &str) -> App {
    let manifest = format!("name = \"Tool\"\nrepository = \"https://github.com/a/tool\"\n{extra}");
    let mut a = App {
        manifest: Manifest::parse(&manifest, "tool").unwrap(),
        meta: Meta::default(),
    };
    a.meta.latest_version = Some("v1.2.0".into());
    a.meta.assets = vec![Asset {
        name: "tool-x86_64-unknown-linux-musl.tar.gz".into(),
        url: "https://github.com/a/tool/releases/download/v1.2.0/tool-x86_64-unknown-linux-musl.tar.gz".into(),
        size: 10,
        digest: Some(format!("sha256:{}", "c".repeat(64))),
    }];
    a
}

fn linux_host(managers: &[Manager]) -> Host {
    Host {
        platform: Platform {
            os: Os::Linux,
            arch: Arch::X86_64,
        },
        managers: managers.to_vec(),
        dpkg: false,
        rpm: false,
    }
}

fn preferring() -> Config {
    Config {
        use_package_managers: true,
        prefer_package_managers: true,
        ..Config::default()
    }
}

fn is_download(p: &Plan) -> bool {
    matches!(p.action, Action::Download { .. })
}

fn package_of(p: &Plan) -> Option<(Manager, &str)> {
    match &p.action {
        Action::Package { manager, package } => Some((*manager, package.as_str())),
        Action::Download { .. } => None,
    }
}

#[test]
fn direct_download_stays_the_default() {
    assert!(!Config::default().prefer_package_managers);
    let a = linux_app("[packages]\npacman = \"tool-bin\"");
    let p = plan(&a, &linux_host(&[Manager::Pacman]), &Config::default()).unwrap();
    assert!(is_download(&p), "{:?}", p.action);
}

#[test]
fn preferred_system_package_wins_over_a_fitting_download() {
    let a = linux_app("[packages]\npacman = \"tool-bin\"");
    let p = plan(&a, &linux_host(&[Manager::Pacman]), &preferring()).unwrap();
    assert_eq!(package_of(&p), Some((Manager::Pacman, "tool-bin")));
    assert_eq!(p.verification, Verification::PackageManager);
}

#[test]
fn preferred_managers_follow_the_preference_order() {
    // Apt comes before pacman in Manager::preference(Linux).
    let a = linux_app("[packages]\npacman = \"tool-bin\"\napt = \"tool-deb\"");
    let p = plan(&a, &linux_host(&[Manager::Pacman, Manager::Apt]), &preferring()).unwrap();
    assert_eq!(package_of(&p), Some((Manager::Apt, "tool-deb")));
}

#[test]
fn preference_without_the_listed_manager_downloads() {
    let a = linux_app("[packages]\npacman = \"tool-bin\"");
    // pacman is listed but not on this machine; apt is, but not listed.
    let p = plan(&a, &linux_host(&[Manager::Apt]), &preferring()).unwrap();
    assert!(is_download(&p), "{:?}", p.action);
    let p = plan(&a, &linux_host(&[]), &preferring()).unwrap();
    assert!(is_download(&p), "{:?}", p.action);
}

#[test]
fn cargo_is_not_a_system_package_manager() {
    let all = [Manager::Pacman, Manager::CargoBinstall, Manager::Cargo];
    // A crate name alone.
    let mut a = linux_app("");
    a.meta.crate_name = Some("tool".into());
    let p = plan(&a, &linux_host(&all), &preferring()).unwrap();
    assert!(is_download(&p), "{:?}", p.action);
    // Cargo listed in [packages].
    let a = linux_app("[packages]\ncargo = \"tool\"\ncargo-binstall = \"tool\"");
    let p = plan(&a, &linux_host(&all), &preferring()).unwrap();
    assert!(is_download(&p), "{:?}", p.action);
}

#[test]
fn preference_needs_package_managers_allowed() {
    let a = linux_app("[packages]\npacman = \"tool-bin\"");
    let off = Config {
        use_package_managers: false,
        prefer_package_managers: true,
        ..Config::default()
    };
    let p = plan(&a, &linux_host(&[Manager::Pacman]), &off).unwrap();
    assert!(is_download(&p), "{:?}", p.action);
}

#[test]
fn preference_wins_over_a_release_override() {
    let a = linux_app(
        "[packages]\npacman = \"tool-bin\"\n\n[install.linux]\ntype = \"github-release\"\nasset_pattern = \"*linux-musl*\"",
    );
    let host = linux_host(&[Manager::Pacman]);
    // Without the preference the override's download is planned.
    assert!(is_download(&plan(&a, &host, &Config::default()).unwrap()));
    let p = plan(&a, &host, &preferring()).unwrap();
    assert_eq!(package_of(&p), Some((Manager::Pacman, "tool-bin")));
}

#[test]
fn updates_stay_with_the_direct_download() {
    let a = linux_app("[packages]\npacman = \"tool-bin\"");
    let host = linux_host(&[Manager::Pacman]);
    let p = update_plan(&a, &host, &preferring()).unwrap();
    assert!(is_download(&p), "{:?}", p.action);
    assert_eq!(p.version, "v1.2.0");
    // Otherwise it plans like an installation.
    assert_eq!(
        update_plan(&a, &host, &Config::default()).unwrap(),
        plan(&a, &host, &Config::default()).unwrap()
    );
}

#[test]
fn old_config_files_load_without_the_preference() {
    let old = "theme = \"dark\"\nregistry_url = \"https://example.com/index.json\"\nuse_package_managers = true\n";
    let c: Config = toml::from_str(old).unwrap();
    assert!(!c.prefer_package_managers);
    assert!(c.use_package_managers);
    let saved = toml::to_string(&Config::default()).unwrap();
    assert!(!saved.contains("prefer_package_managers"), "{saved}");
    // Turned on, it is saved and read back.
    let on = Config {
        prefer_package_managers: true,
        ..Config::default()
    };
    let saved = toml::to_string(&on).unwrap();
    assert!(saved.contains("prefer_package_managers"), "{saved}");
    assert_eq!(toml::from_str::<Config>(&saved).unwrap(), on);
}

#[test]
fn a_missing_check_stops_the_installation() {
    use Verification::*;
    assert!(keeps_promise(PublisherChecksum, Unverified, "x").is_err());
    assert!(keeps_promise(PublisherChecksum, GithubDigest, "x").is_ok());
    assert!(keeps_promise(Unverified, Unverified, "x").is_ok());
}

#[test]
fn someone_elses_program_is_never_removed_or_overwritten() {
    let dir = crate::archive::tests::temp_dir("ours");
    let paths = Paths::under(dir.clone());
    let host = Host {
        platform: Platform::current().unwrap(),
        managers: Vec::new(),
        dpkg: false,
        rpm: false,
    };
    let name = format!("tool{}", host.platform.exe_suffix());
    let app = app(&["tool"]);
    let install = |data: &str| {
        let content = dir.join("content");
        fs::create_dir_all(&content).unwrap();
        fs::write(content.join(&name), data).unwrap();
        let r = Receipt {
            id: app.id().into(),
            name: "Tool".into(),
            version: "1".into(),
            method: Method::Managed { format: Format::Zip },
            source: String::new(),
            verification: Verification::GithubDigest,
            installed_at: 0,
            files: Vec::new(),
            executables: Vec::new(),
            launch: None,
            gui: false,
            replaces: Vec::new(),
            copies: Default::default(),
        };
        let r = place(&app, &host, &paths, &content, &[ex(&name, true)], r)?;
        receipts::save(&paths, &r)?;
        Ok::<_, Error>(r)
    };
    install("one").unwrap();
    let r = install("two").unwrap();
    let link = paths.bin.join(&name);
    assert_eq!(fs::read_to_string(&link).unwrap(), "two");

    // An app that updates itself replaces its own file, where it was started.
    let own = paths.apps.join(app.id()).join(&name);
    fs::remove_file(&own).unwrap();
    fs::write(&own, "updated itself").unwrap();
    install("two").unwrap();

    // The user puts their own program there.
    fs::remove_file(&link).unwrap();
    fs::write(&link, "own").unwrap();
    assert!(install("three").unwrap_err().0.contains("was changed"));
    let out = uninstall(&r, &paths, false).unwrap();
    assert_eq!(out.kept, std::slice::from_ref(&link));
    assert_eq!(fs::read_to_string(&link).unwrap(), "own");
    assert!(!paths.apps.join(app.id()).exists());

    // Without that, everything goes, also what an update had to leave.
    fs::remove_file(&link).unwrap();
    let r = install("four").unwrap();
    let left = paths.apps.join(format!(".{}.old-123", app.id()));
    let mine = paths.apps.join(format!(".{}.old-mine", app.id()));
    fs::create_dir_all(&left).unwrap();
    fs::create_dir_all(&mine).unwrap();
    // A program that was running during an update was moved aside in bin.
    let running = paths.bin.join("tool.old-1797530285");
    fs::write(&running, "two").unwrap();
    // The user's own backups look much the same, dated or not.
    let backups = ["tool.old-1", "tool.old-20261217193000"].map(|n| paths.bin.join(n));
    for b in &backups {
        fs::write(b, "own").unwrap();
    }
    let folder = paths.bin.join("tool.old-1797530286");
    fs::create_dir_all(&folder).unwrap();
    assert!(uninstall(&r, &paths, false).unwrap().kept.is_empty());
    assert!(!link.exists() && !left.exists() && mine.exists());
    // Only Windows needs to move programs aside, so elsewhere it is not ours.
    assert_eq!(running.exists(), !cfg!(windows));
    assert!(backups.iter().all(|b| b.exists()) && folder.exists());
    fs::remove_dir_all(dir).ok();
}

#[cfg(unix)]
#[test]
fn apps_are_not_taken_from_behind_links() {
    let dir = crate::archive::tests::temp_dir("bundle");
    fs::create_dir_all(dir.join("system/Other.app")).unwrap();
    fs::create_dir_all(dir.join("image")).unwrap();
    std::os::unix::fs::symlink(dir.join("system"), dir.join("image/Applications")).unwrap();
    assert_eq!(find_app_bundle(&dir.join("image")), None);
    fs::create_dir_all(dir.join("image/Tool.app")).unwrap();
    assert_eq!(find_app_bundle(&dir.join("image")), Some(dir.join("image/Tool.app")));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn libraries_are_not_installed() {
    let mut a = app(&[]);
    a.manifest.kind = Kind::Library;
    let host = Host::detect().unwrap();
    assert!(plan(&a, &host, &Config::default()).unwrap_err().0.contains("cargo add"));
}

#[test]
fn updates_compare_versions() {
    let mut a = app(&[]);
    a.meta.latest_version = Some("v2.0.0".into());
    let index = Index {
        schema: 1,
        generated_at: String::new(),
        apps: vec![a],
        incumbents: vec![],
        rustyard: None,
    };
    let r = Receipt {
        id: "tool".into(),
        name: "Tool".into(),
        version: "v1.0.0".into(),
        method: Method::Managed { format: Format::Zip },
        source: String::new(),
        verification: Verification::Unverified,
        installed_at: 0,
        files: vec![],
        executables: vec![],
        launch: None,
        gui: false,
        replaces: vec![],
        copies: Default::default(),
    };
    assert_eq!(updates(&index, std::slice::from_ref(&r)).len(), 1);
    let current = Receipt {
        version: "2.0.0".into(),
        ..r
    };
    assert!(updates(&index, &[current]).is_empty());
}
