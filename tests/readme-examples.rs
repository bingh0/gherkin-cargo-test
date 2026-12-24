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
    // The README has seven Rust blocks and the notes one: fewer means that
    // the reading of the files broke, not that examples were removed.
    assert!(places.len() >= 8, "the Rust blocks found: {places:?}");
    fs::write(dir.join("Cargo.toml"), manifest).expect("write the manifest");

    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy();
        if k.starts_with("CARGO_") || k == "RUSTFLAGS" || k.starts_with("RUSTC") {
            cmd.env_remove(k.as_ref());
        }
    }
    let out = cmd
        .current_dir(&dir)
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
