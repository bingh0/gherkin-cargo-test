// Every Rust example of the README and of the release notes of 0.13.0
// compiles against this crate. The blocks are taken from the two files as
// they are in the repository, written into a small project in a temporary
// folder, and checked by cargo (`cargo check --tests`, with no network).
//
// A block that holds `fn main()` or `#[test]` is a whole test file and is
// compiled as written. Any other block is a part of one: it is put inside the
// few lines below that give it the names it uses. A part that fits neither
// wrapper fails the test, so a new example cannot go unchecked.

use std::fs;
use std::path::Path;
use std::process::Command;

/// What a part of a test file may use without defining it.
const NAMES: &str = r#"#![allow(unused)]
use gherkin_cargo_test::{Features, StepRegistry};
use std::path::PathBuf;
use std::process::Command;

#[derive(Default)]
struct World {
    dir: Option<PathBuf>,
}

fn counter_steps(_: &mut StepRegistry<World>) {}
fn smoothing_steps(_: &mut StepRegistry<World>) {}
fn job_steps(_: &mut StepRegistry<World>) {}

fn mkdtemp() -> PathBuf {
    std::env::temp_dir()
}
"#;

/// The ```rust blocks of a Markdown text, each with the line it starts on.
fn rust_blocks(text: &str) -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, String)> = None;
    for (i, line) in text.lines().enumerate() {
        match &mut open {
            None if line.trim_end() == "```rust" => open = Some((i + 1, String::new())),
            None => {}
            Some(_) if line.trim_end() == "```" => blocks.push(open.take().expect("open")),
            Some((_, body)) => {
                body.push_str(line);
                body.push('\n');
            }
        }
    }
    assert!(open.is_none(), "a ```rust block that is not closed");
    blocks
}

/// The test file for one block, and whether it has a `main` of its own.
fn test_file(place: &str, block: &str) -> (String, bool) {
    if block.contains("\nfn main()") || block.starts_with("fn main()") {
        return (block.to_string(), true);
    }
    if block.contains("#[test]") {
        return (block.to_string(), false);
    }
    let first = block.trim_start();
    if first.starts_with("Features::new(") {
        return (format!("{NAMES}\nfn main() {{\n{block}}}\n"), true);
    }
    if first.starts_with("reg.") {
        return (
            format!("{NAMES}\nfn steps(reg: &mut StepRegistry<World>) {{\n{block}}}\n\nfn main() {{}}\n"),
            true,
        );
    }
    panic!("{place}: a Rust block that is neither a whole test file nor a part this test knows how to wrap:\n{block}");
}

/// cargo in the folder `dir`, with nothing inherited that changes what it
/// builds or what the built test target does.
fn cargo(dir: &Path) -> Command {
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy();
        if k.starts_with("CARGO_")
            || k.starts_with("RUSTC")
            || k.starts_with("ABDD_")
            || k.starts_with("NEXTEST")
            || k.starts_with("GCT_")
            || k.starts_with("CLICOLOR")
            || ["RUSTFLAGS", "GITHUB_ACTIONS", "CLAUDECODE", "NO_COLOR"].contains(&k.as_ref())
        {
            cmd.env_remove(k.as_ref());
        }
    }
    cmd.current_dir(dir);
    cmd
}

#[test]
fn every_rust_example_of_the_readme_and_of_the_release_notes_compiles() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("gct-readme-examples-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("tests")).expect("make the project");
    fs::create_dir_all(dir.join("src")).expect("make the project");
    fs::write(dir.join("src/lib.rs"), "").expect("write the library");
    fs::copy(repo.join("Cargo.lock"), dir.join("Cargo.lock")).expect("copy the lock file");

    let mut manifest = format!(
        "[package]\nname = \"readme-examples\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n\n[dev-dependencies]\ngherkin-cargo-test = {{ path = {:?} }}\n",
        repo.display().to_string()
    );
    let mut places = Vec::new();
    for file in ["README.md", "docs/release-notes-0.13.0.md"] {
        let text = fs::read_to_string(repo.join(file)).expect(file);
        for (line, block) in rust_blocks(&text) {
            let place = format!("{file}:{line}");
            let (source, own_main) = test_file(&place, &block);
            let name = format!("block_{}", places.len());
            fs::write(
                dir.join(format!("tests/{name}.rs")),
                format!("// {place}\n{source}"),
            )
            .expect("write a block");
            manifest.push_str(&format!("\n[[test]]\nname = \"{name}\"\n"));
            if own_main {
                manifest.push_str("harness = false\n");
            }
            places.push(place);
        }
    }
    // Fewer than eight Rust blocks means that the reading of the two files
    // broke, not that examples were removed.
    assert!(places.len() >= 8, "the Rust blocks found: {places:?}");
    fs::write(dir.join("Cargo.toml"), manifest).expect("write the manifest");

    let out = cargo(&dir)
        .env("CARGO_TARGET_DIR", repo.join("target/readme-examples"))
        .args(["check", "--tests", "--offline", "--color", "never"])
        .output()
        .expect("run cargo");
    assert!(
        out.status.success(),
        "an example does not compile. The blocks, in order: {places:?}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The two guards of the quick start, each against the mistake it is for, and
/// the same file without it, where the green still stands (a declared limit:
/// README, "Known limits"). The files are the README's own quick start, with
/// one thing changed.
#[test]
fn the_guards_of_the_quick_start_turn_three_greens_that_the_runner_cannot_see() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let readme = fs::read_to_string(repo.join("README.md")).expect("the README");
    let quick = rust_blocks(&readme)
        .into_iter()
        .map(|(_, block)| block)
        .find(|b| b.contains("fn counter_steps"))
        .expect("the quick start");
    let guard = quick.find("#[test]").expect("the #[test] guard");
    let main = quick.find("// `-> !`").expect("the guard on main");
    let changed = |from: &str, to: &str| {
        assert_eq!(
            quick.matches(from).count(),
            1,
            "{from:?} in the quick start"
        );
        quick.replace(from, to)
    };
    let without_test = format!("{}{}", &quick[..guard], &quick[main..]);
    let plain = changed("fn main() -> ! {", "fn main() {");
    let early = (
        "fn main() -> ! {",
        "fn main() -> ! {\n    if true {\n        return;\n    }",
    );
    // Name, `harness = false`, the file.
    let targets = [
        ("guarded", true, quick.clone()),
        ("no_entry", false, quick.clone()),
        ("no_entry_bare", false, without_test),
        ("forgot", true, changed("\n        .run()", "\n        ;")),
        (
            "forgot_bare",
            true,
            plain.replace("\n        .run()", "\n        ;"),
        ),
        ("early", true, changed(early.0, early.1)),
        (
            "early_bare",
            true,
            plain.replace(
                "fn main() {",
                "fn main() {\n    if true {\n        return;\n    }",
            ),
        ),
    ];

    let dir = std::env::temp_dir().join(format!("gct-quick-guards-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for folder in ["src", "tests", "features"] {
        fs::create_dir_all(dir.join(folder)).expect("make the project");
    }
    fs::write(dir.join("src/lib.rs"), "").expect("write the library");
    fs::copy(repo.join("Cargo.lock"), dir.join("Cargo.lock")).expect("copy the lock file");
    fs::write(
        dir.join("features/counter.feature"),
        "Feature: Counter\n  Scenario: increment once\n    Given a counter at 0\n    When I add 5\n    Then the counter is 5\n",
    )
    .expect("write the feature");
    let mut manifest = format!(
        "[package]\nname = \"quick-guards\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n\n[dev-dependencies]\ngherkin-cargo-test = {{ path = {:?} }}\n",
        repo.display().to_string()
    );
    for (name, own_main, source) in &targets {
        fs::write(dir.join(format!("tests/{name}.rs")), source).expect("write a target");
        manifest.push_str(&format!("\n[[test]]\nname = \"{name}\"\n"));
        if *own_main {
            manifest.push_str("harness = false\n");
        }
    }
    fs::write(dir.join("Cargo.toml"), manifest).expect("write the manifest");

    let test = |name: &str| {
        let out = cargo(&dir)
            .env("CARGO_TARGET_DIR", repo.join("target/readme-examples"))
            .args(["test", "--offline", "--color", "never", "--test", name])
            .output()
            .expect("run cargo");
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (ok, stdout, stderr) = test("guarded");
    // The scenario's own line: the runner's checks alone also say "passed".
    assert!(
        ok && stdout
            .lines()
            .any(|l| l.starts_with("test Counter :: increment once ") && l.ends_with("... ok")),
        "{stdout}{stderr}"
    );
    // No `harness = false`: the `#[test]` fails; without it, nothing runs.
    let (ok, stdout, stderr) = test("no_entry");
    assert!(
        !ok && stdout
            .contains("add `harness = false` to this target in Cargo.toml: its main never ran"),
        "{stdout}{stderr}"
    );
    let (ok, stdout, stderr) = test("no_entry_bare");
    assert!(ok && stdout.contains("running 0 tests"), "{stdout}{stderr}");
    // `-> !`: neither mistake compiles; without it, each is green and silent.
    for (guarded, bare, error) in [
        ("forgot", "forgot_bare", "error[E0308]"),
        ("early", "early_bare", "error[E0069]"),
    ] {
        let (ok, stdout, stderr) = test(guarded);
        assert!(!ok && stderr.contains(error), "{guarded}: {stdout}{stderr}");
        let (ok, stdout, stderr) = test(bare);
        assert!(
            ok && !stdout.contains("test result"),
            "{bare}: {stdout}{stderr}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}
