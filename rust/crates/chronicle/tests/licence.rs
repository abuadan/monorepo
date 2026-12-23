//! Chronicle's licence is stated for every crate, and its texts are there in full (D92).

use std::collections::BTreeSet;

const WORKSPACE: &str = include_str!("../../../Cargo.toml");
const LOCK: &str = include_str!("../../../Cargo.lock");

macro_rules! manifest {
    ($name:literal) => {
        ($name, include_str!(concat!("../../", $name, "/Cargo.toml")))
    };
}

/// Every crate's manifest.
const MANIFESTS: &[(&str, &str)] = &[
    manifest!("acme-dialect"),
    manifest!("chronicle"),
    manifest!("chronicle-ast"),
    manifest!("chronicle-authoring"),
    manifest!("chronicle-benchmark"),
    manifest!("chronicle-binder"),
    manifest!("chronicle-catalog"),
    manifest!("chronicle-cli"),
    manifest!("chronicle-diagnostics"),
    manifest!("chronicle-dialect-testing"),
    manifest!("chronicle-dialects"),
    manifest!("chronicle-language"),
    manifest!("chronicle-lexer"),
    manifest!("chronicle-parser"),
    manifest!("chronicle-source"),
    manifest!("chronicle-syntax"),
    manifest!("chronicle-types"),
    manifest!("chronicle-views"),
];

/// The lines of one table of a manifest, without its header.
fn table<'a>(manifest: &'a str, header: &str) -> Vec<&'a str> {
    manifest
        .lines()
        .skip_while(|line| *line != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .collect()
}

/// The workspace's crates: the packages in `Cargo.lock` that come from no registry.
fn workspace_crates() -> BTreeSet<&'static str> {
    LOCK.split("[[package]]")
        .skip(1)
        .filter(|package| !package.contains("\nsource = "))
        .filter_map(|package| {
            package
                .lines()
                .find_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"'))
        })
        .collect()
}

#[test]
fn the_workspace_states_the_lgpl() {
    let package = table(WORKSPACE, "[workspace.package]");
    assert!(
        package.contains(&"license = \"LGPL-3.0-only\""),
        "{package:?}"
    );
}

#[test]
fn every_crate_takes_the_workspace_licence() {
    let listed: BTreeSet<_> = MANIFESTS.iter().map(|(name, _)| *name).collect();
    assert_eq!(listed, workspace_crates(), "MANIFESTS lists every crate");

    let without: Vec<_> = MANIFESTS
        .iter()
        .filter(|(_, manifest)| !table(manifest, "[package]").contains(&"license.workspace = true"))
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(without, [""; 0], "crates that do not take the licence");
}

/// The LGPL is a set of additions to the GPL, so both texts go with the code. Their lengths are
/// those of the files the Free Software Foundation publishes: neither may be cut or edited.
#[test]
fn both_licence_texts_are_whole() {
    for (text, title, length) in [
        (
            include_str!("../../../COPYING.LESSER"),
            "GNU LESSER GENERAL PUBLIC LICENSE",
            7_652,
        ),
        (
            include_str!("../../../COPYING"),
            "GNU GENERAL PUBLIC LICENSE",
            35_149,
        ),
    ] {
        let mut lines = text.lines().map(str::trim);
        assert_eq!(lines.next(), Some(title));
        assert_eq!(lines.next(), Some("Version 3, 29 June 2007"), "{title}");
        assert_eq!(text.len(), length, "{title}");
    }
}
