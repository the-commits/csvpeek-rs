//! The version number, Cargo.lock and the changelog must agree, and the number must
//! follow Semantic Versioning. Between releases the version carries the suffix `-dev`.

use semver::Version;

const PRE_RELEASE: &str = "dev";
const MANIFEST_VERSION: &str = env!("CARGO_PKG_VERSION");
const PACKAGE: &str = env!("CARGO_PKG_NAME");

fn read(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The version of this package in the text of Cargo.lock.
fn locked_version(lock: &str) -> Option<&str> {
    let (_, package) = lock.split_once(&format!("name = \"{PACKAGE}\""))?;
    let (_, version) = package.split_once("version = \"")?;
    version.split_once("\"").map(|(version, _)| version)
}

/// `YYYY-MM-DD`, so that dates sort as text.
fn is_date(text: &str) -> bool {
    text.len() == 10
        && text.char_indices().all(|(i, c)| match i {
            4 | 7 => c == '-',
            _ => c.is_ascii_digit(),
        })
}

/// Everything that is wrong, one line per fault.
fn faults(version: &str, locked: Option<&str>, changelog: &str) -> Vec<String> {
    let mut faults = Vec::new();
    let version = match Version::parse(version) {
        Ok(version) => version,
        Err(e) => return vec![format!("not a semantic version: {e}")],
    };
    if locked != Some(version.to_string().as_str()) {
        faults.push(format!("Cargo.lock has {locked:?}"));
    }

    let mut unreleased = None;
    let mut released: Vec<(Version, &str)> = Vec::new();
    for section in changelog.split("\n## ").skip(1) {
        let (heading, body) = section.split_once('\n').unwrap_or((section, ""));
        if heading == "[Unreleased]" {
            unreleased = Some(body.lines().any(|line| line.starts_with("- ")));
            continue;
        }
        let parts = heading
            .strip_prefix('[')
            .and_then(|rest| rest.split_once("] - "))
            .filter(|(_, date)| is_date(date));
        match parts.map(|(number, date)| (Version::parse(number), date)) {
            Some((Ok(number), date)) if number.pre.is_empty() => released.push((number, date)),
            _ => faults.push(format!("bad heading: {heading}")),
        }
    }
    for pair in released.windows(2) {
        if pair[0].0 <= pair[1].0 || pair[0].1 < pair[1].1 {
            faults.push(format!("{} is not above {}", pair[0].0, pair[1].0));
        }
    }

    let newest = released.first().map(|(number, _)| number);
    if version.pre.is_empty() {
        if newest != Some(&version) {
            faults.push(format!("the newest heading is {newest:?}"));
        }
        if unreleased == Some(true) {
            faults.push(format!("unreleased changes need a -{PRE_RELEASE} version"));
        }
    } else {
        if version.pre.as_str() != PRE_RELEASE {
            faults.push(format!("the suffix is -{}", version.pre));
        }
        if unreleased.is_none() {
            faults.push("no Unreleased section".to_string());
        }
        if newest.is_some_and(|newest| version <= *newest) {
            faults.push(format!("not above the released {newest:?}"));
        }
    }
    faults
}

#[test]
fn version_lock_file_and_changelog_agree() {
    let found = faults(
        MANIFEST_VERSION,
        locked_version(&read("Cargo.lock")),
        &read("CHANGELOG.md"),
    );
    assert!(found.is_empty(), "{MANIFEST_VERSION}: {found:#?}");
}

#[test]
fn readme_does_not_repeat_the_version() {
    let number = Version::parse(MANIFEST_VERSION).unwrap();
    let number = format!("{}.{}.{}", number.major, number.minor, number.patch);
    assert!(!read("README.md").contains(&number), "README.md: {number}");
}

/// Every version against every changelog. The table says which pairs are right.
#[test]
fn faults_are_found_in_every_combination() {
    const UNRELEASED: &str = "\n## [Unreleased]\n\n- new\n";
    const EMPTY: &str = "\n## [Unreleased]\n";
    const V1: &str = "\n## [0.1.1] - 2026-07-06\n\n- b\n\n## [0.1.0] - 2025-05-21\n\n- a\n";
    const V2: &str = "\n## [0.2.0] - 2026-12-31\n\n- c\n";
    let changelogs = [
        ("open", format!("# C\n{UNRELEASED}{V1}")),
        ("closed", format!("# C\n{V2}{V1}")),
        ("closed, empty Unreleased", format!("# C\n{EMPTY}{V2}{V1}")),
        ("reopened", format!("# C\n{UNRELEASED}{V2}{V1}")),
        ("wrong order", format!("# C\n{UNRELEASED}{V1}{V2}")),
        ("undated", format!("# C\n{UNRELEASED}\n## [0.1.1]\n")),
        (
            "prefixed",
            format!("# C\n{UNRELEASED}\n## [v0.1.1] - 2026-07-06\n"),
        ),
        (
            "suffixed",
            format!("# C\n{UNRELEASED}\n## [0.1.1-dev] - 2026-07-06\n"),
        ),
        (
            "bad date",
            format!("# C\n{UNRELEASED}\n## [0.1.1] - 6 July 26\n"),
        ),
    ];
    let versions = [
        "0.2.0-dev",
        "0.2.0",
        "0.3.0-dev",
        "0.1.1",
        "0.1.1-dev",
        "0.2.0-beta",
        "0.2",
        "v0.2.0",
        "00.2.0",
    ];
    let right = [
        ("0.2.0-dev", "open"),
        ("0.3.0-dev", "open"),
        ("0.2.0", "closed"),
        ("0.2.0", "closed, empty Unreleased"),
        ("0.3.0-dev", "closed, empty Unreleased"),
        ("0.3.0-dev", "reopened"),
    ];
    let mut runs = 0;
    for version in versions {
        for (name, changelog) in &changelogs {
            for locked in [Some(version), Some("9.9.9"), None] {
                let expected = locked == Some(version) && right.contains(&(version, name));
                let found = faults(version, locked, changelog);
                assert_eq!(
                    found.is_empty(),
                    expected,
                    "{version}, {name}, {locked:?}: {found:?}"
                );
                runs += 1;
            }
        }
    }
    assert_eq!(runs, 243);
}
