// What the published crate holds of `scope/`: the feature files, which the
// packaged test target `features-0-13` reads, and none of the papers beside
// them. Only `exclude` in Cargo.toml decides it, and nothing else in the
// repository shows a fault there.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

const FEATURES: &str = "scope/0.13/features";

/// The names cargo would pack.
fn listed(repo: &Path) -> Vec<String> {
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    for (k, _) in std::env::vars_os() {
        // What the cargo that runs this test set for it. Not the folder that
        // holds the downloaded crates, which a host may keep elsewhere.
        if k.to_string_lossy().starts_with("CARGO_") && k != "CARGO_HOME" {
            cmd.env_remove(&k);
        }
    }
    let out = cmd
        .current_dir(repo)
        .env("CARGO_TARGET_DIR", repo.join("target/package-list"))
        .args(["package", "--list", "--allow-dirty", "--offline"])
        .output()
        .expect("run cargo");
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "cargo package --list: {errors}");
    let text = String::from_utf8_lossy(&out.stdout).replace('\\', "/");
    text.lines().map(str::to_string).collect()
}

/// Every file under `dir`, by its path from `repo`.
fn walk(repo: &Path, dir: &str, out: &mut Vec<String>) {
    for entry in fs::read_dir(repo.join(dir)).expect("list a folder") {
        let entry = entry.expect("entry");
        let name = format!("{dir}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            walk(repo, &name, out);
        } else {
            out.push(name);
        }
    }
}

#[test]
fn of_the_scope_folder_the_crate_ships_the_feature_files_and_nothing_else() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut packed = Vec::new();
    // Only the unpacked crate has this file, and there cargo lists nothing:
    // what lies under `scope/` is what was packed.
    if repo.join("Cargo.toml.orig").exists() {
        walk(repo, "scope", &mut packed);
    } else {
        packed = listed(repo);
        packed.retain(|name| name.starts_with("scope/"));
    }
    let packed: BTreeSet<String> = packed.into_iter().collect();

    let mut features = Vec::new();
    walk(repo, FEATURES, &mut features);
    let features: BTreeSet<String> = features
        .into_iter()
        .filter(|name| name.ends_with(".feature"))
        .collect();
    assert!(features.len() >= 16, "the contract's files: {features:?}");
    assert_eq!(packed, features);
}
