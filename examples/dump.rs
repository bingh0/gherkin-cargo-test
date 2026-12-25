// Canonical AST dump for differential parity testing against the node
// sibling: run the SAME .feature corpus through both parsers and compare the
// dumps byte-for-byte. gherkin-node-test ships the mirror dumper; neither
// side hand-writes expectations, so the corpus can't drift in tandem with
// either implementation.
//
//   cargo run --example dump -- path/to/file.feature
//
// One record per line, tab-separated; every free-text field is escaped
// (\ → \\, tab → \t, newline → \n) so cells containing separators stay
// unambiguous:
//   REJECT <line>                     the parser rejected the file
//   FEATURE <name>
//   BSTEP <line> <keyword> <text>     background step
//   ROW <c1> <c2> ...                 data-table row of the preceding step
//   SCENARIO <line> <name>
//   TAGS <t1> <t2> ...                only when non-empty
//   STEP <line> <keyword> <text>
//   OUTLINE <line> <rows> <header_line> <name>  one per source Scenario Outline
//   OHEADER <c1> <c2> ...             the outline's Examples header columns
//   OPLACEHOLDERS <p1> ...            referenced placeholder names (may be bare)
//   NARRATIVE <line> <in_body> <text> a line the parser dropped as narrative
//   TAGLINE <line> <tag>              every tag of the file with its line (0.13.0)
//
// With --lint, dumps lint_feature's findings instead (nothing for a clean
// file) — finding TEXT is part of the parity contract with the node sibling;
// --lint-strict does the same through lint_feature_strict, so strict-mode
// promotion and the strict-only rules stay under differential coverage too:
//   FINDING <rule> <severity> <line> <message>

use gherkin_cargo_test::{lint_feature, lint_feature_strict, parse_feature, Step};

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

fn dump_step(prefix: &str, st: &Step) {
    println!(
        "{prefix}\t{}\t{}\t{}",
        st.line,
        esc(&st.keyword),
        esc(&st.text)
    );
    if let Some(table) = &st.table {
        for row in table {
            let cells: Vec<String> = row.iter().map(|c| esc(c)).collect();
            println!("ROW\t{}", cells.join("\t"));
        }
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let lint = args.first().map(|a| a == "--lint").unwrap_or(false);
    let lint_strict = args.first().map(|a| a == "--lint-strict").unwrap_or(false);
    if lint || lint_strict {
        args.remove(0);
    }
    let path = args.into_iter().next().unwrap_or_else(|| {
        eprintln!("usage: dump [--lint | --lint-strict] <file.feature>");
        std::process::exit(2);
    });
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        eprintln!("READ ERROR {path}: {e}");
        std::process::exit(2);
    });
    if lint || lint_strict {
        let findings = if lint_strict {
            lint_feature_strict(&text, &path)
        } else {
            lint_feature(&text, &path)
        };
        for f in findings {
            println!(
                "FINDING\t{}\t{}\t{}\t{}",
                f.rule.as_str(),
                f.severity.as_str(),
                f.line,
                esc(&f.message)
            );
        }
        return;
    }
    match parse_feature(&text, &path) {
        Err(e) => println!("REJECT\t{}", e.line),
        Ok(p) => {
            println!("FEATURE\t{}", esc(&p.feature));
            for st in &p.background {
                dump_step("BSTEP", st);
            }
            for sc in &p.scenarios {
                println!("SCENARIO\t{}\t{}", sc.line, esc(&sc.name));
                if !sc.tags.is_empty() {
                    let tags: Vec<String> = sc.tags.iter().map(|t| esc(t)).collect();
                    println!("TAGS\t{}", tags.join("\t"));
                }
                for st in &sc.steps {
                    dump_step("STEP", st);
                }
            }
            for o in &p.outlines {
                println!(
                    "OUTLINE\t{}\t{}\t{}\t{}",
                    o.line,
                    o.rows,
                    o.header_line,
                    esc(&o.name)
                );
                let header: Vec<String> = o.header.iter().map(|c| esc(c)).collect();
                println!("OHEADER\t{}", header.join("\t"));
                // Always emitted, possibly bare: an outline referencing no
                // placeholders at all is legal (every column then warns
                // unused), and an unconditional record keeps the dumps aligned.
                let ph: Vec<String> = o.placeholders.iter().map(|c| esc(c)).collect();
                println!("OPLACEHOLDERS\t{}", ph.join("\t"));
            }
            for n in &p.narrative {
                println!("NARRATIVE\t{}\t{}\t{}", n.line, n.in_body, esc(&n.text));
            }
            for t in &p.tag_lines {
                println!("TAGLINE\t{}\t{}", t.line, esc(&t.tag));
            }
        }
    }
}
