# Differential parity harness — gherkin-cargo-test vs gherkin-node-test

The dialect is an implicit spec duplicated across two parsers. Hand-ported
test suites can drift in tandem with the implementation they check; this
harness can't: it runs the SAME `.feature` corpus through both parsers and
compares canonical AST dumps **byte-for-byte**. Disagreement is the finding —
no case carries a hand-written expectation.

The rust side is `examples/dump.rs`; the node side is `dump-node.js` (same
format, documented in dump.rs). Point `GNT_PATH` at the `index.js` of a
gherkin-node-test checkout (the default is a checkout beside this one,
`../gherkin-node-test/index.js`).

```sh
cargo build --example dump          # once, from the repo root
node tools/parity/run-parity.js     # curated corpus: grammar + every rejection-matrix row
node tools/parity/fuzz.js 2000 999  # hostile fuzz (reject-heavy), deterministic by seed
node tools/parity/fuzz-valid.js 2000 715  # valid-biased fuzz (accept-path: expansion, escapes, tags)
```

Every run is reproducible: the fuzzers use a seeded xorshift PRNG, and any
divergence prints both dumps plus the offending generated file (kept in
`fuzz-out/` / `fuzz-valid-out/`).

Both dumpers also take `--lint`: the finding stream (`FINDING rule severity
line message`) is compared the same way, so `lint_feature` here and
`lintFeature` in node are held to IDENTICAL finding text — rules, lines, and
message wording. The fuzzers compare both streams per generated file.

Status 2026-07-16: AST parity — 59 curated + 8,000 fuzz cases (4 seeds), zero
divergence, node 0.4.0 (`24f5a76`) vs cargo 0.2.0 (`6c14113`). Lint parity —
64 curated cases (128 case-modes, including the banned-word matrix and the
Unicode-folding hostiles) + 6,000 fuzz cases with thousands of non-empty
finding streams, zero divergence, node 0.4.0 vs cargo 0.4.0. The sibling
versions now track the shared dialect+linter surface in lockstep — pinning
the same version on both sides pins one de-facto dialect+lint version. This
harness is the seed of the `gherkin-x-test`
conformance-corpus extraction (bdd-v2-plan §4): when that repo exists, the
curated corpus in `corpus.js` becomes its first accept/reject cases and this
directory shrinks to an adapter.

Status 2026-07-22 (0.5.0): both dumps gained `NARRATIVE <line> <in_body>
<text>` records — the parser-side narrative capture is itself part of the
parity surface now, since `near-miss-keyword` reads findings off it. Fuzzer
pools gained wrong-case step keywords and wrong-form construct headers (plus
quiet lookalikes: plurals, `rule:`, `example:`, glued `scenarioutline:`).
128 curated case-modes + 8,000 fuzz cases (2 seeds per fuzzer), zero
divergence, 919 fuzz files producing 1,227 byte-identical near-miss findings,
node 0.5.0 (`576f974`) vs cargo 0.5.0.

Remaining AST asymmetry (not a dialect divergence — the dump format omits
it): node carries `ParsedFeature.file`; this crate does not. `outlines`
landed here with the linter port, `narrative` with 0.5.0.

Status 2026-07-23 (0.6.0): both dumps gained OUTLINE / OHEADER /
OPLACEHOLDERS records — OutlineMeta's new header, header_line, and
placeholders fields (the parse data unused-column reads) are byte-compared
per outline. The fuzz-valid generator now deliberately produces the 0.6.0
shapes: reused titles (duplicate-title, including the cross-construct case),
a zero-scenario variant with an optional near-miss construct line (the
no-scenarios dialect error, hint text included), and a plain scenario
colliding with an outline row's expanded name (the post-expansion backstop).
Run: 144 curated case-modes + 16,000 fuzz cases (4 reject-heavy + 4
valid-biased seeds), zero divergence, node 0.6.0 vs cargo 0.6.0. One
3,000-case sweep of the valid fuzzer alone carried 964 unused-column, 578
duplicate-title (301 via the backstop), 236 no-scenarios (87 with the
near-miss hint) findings — all identical both sides.

Status 2026-08-04 (0.9.0), recorded 2026-08-22: the ledger skipped 0.7.0
and 0.8.0 — that growth (144 → 225 case-modes) lives only in commit
history (`1545354` at 216, `ce3b81b` at 225). The corpus is now 75 curated
cases × 3 modes = **225 case-modes**. Re-run 2026-08-22 against node 0.9.0
(whose shipped parser is byte-identical to its `v0.9.0` tag) vs cargo
0.9.0: 225/225 identical (ast + lint + strict per case), zero divergence.

Status 2026-12-24 (0.13.0): both dumps gained `TAGLINE <line> <tag>` records,
one for every tag of a file with the line it stands on (`tag_lines` here,
`tagLines` in node). The node side must be 0.13.0 or later: an older one has
no tag lines, and every file with a tag then diverges. The curated corpus
gained 42 cases for what 0.13.0 added to the parser and the linter: a leading
byte-order mark (skipped), a second one and one inside a line (refused);
refused characters in a step, a title, a comment, a table cell, the
narrative, above `Feature:` and at a line's edge; characters that are
accepted (a variation selector, `U+FFFD`, a tab, CRLF line ends); the need
tag on a feature, a scenario and an outline, alone and beside `@skip` and
`@todo`; and thirteen near misses of a need tag, with four tags that look
alike and are accepted. Every invisible character in `corpus.js` is written
as an escape, so the file itself holds none. The corpus is now 117 curated
cases × 3 modes = **351 case-modes**. Run against the node sibling's 0.13.0
build vs cargo 0.13.0: 351/351 identical, and 8,000 fuzz cases (seeds 999 and
31337 of `fuzz.js`, 715 and 4242 of `fuzz-valid.js`, 2,000 each), zero
divergence.

The note of 2026-07-23 that accepted a difference between the two parsers on
`U+0085` and `U+FEFF` at a line's edge is removed: from 0.13.0 both refuse the
first and both skip one leading byte-order mark, and the corpus holds both
cases. Not covered: the fuzzers' alphabets hold no refused character and no
need tag, and neither dumper reads a file that is not UTF-8 (the node dumper
decodes such bytes to `U+FFFD` before the parser sees them), so `not-utf8` is
outside this harness. It is held by the vendored tables of
`tests/invisible-characters.rs`.
