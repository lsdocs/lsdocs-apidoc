# Doc-comment lint locations Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Lint findings in doc comments (and Markdown `eval-rst` blocks)
are reported at their exact span in the source file; text whose place
is unknown is not linted.

**Architecture:** `Origin` gains a line map; plugin-sdk maps diagnostic
spans through it; rst-linter skips whole-file rules in fragments;
parser-rst lints fragments that have an origin; apidoc parses each doc
comment piece as a fragment with an origin built from per-line offsets
the extractors record, and passes its diagnostics through unchanged.

**Tech Stack:** Rust 2024, lsdocs-protocol, lsdocs-plugin-sdk,
rst-linter / parser-rst, lsdocs-apidoc and its four extractors, `nur`.

**Spec:** `docs/superpowers/specs/2026-12-17-doc-comment-lint-design.md`
(lsdocs-apidoc). Builds on rst-linter phase 1 (lsdocs-rst
`docs/superpowers/specs/2026-12-16-rst-linter-design.md`).

## Global Constraints

- `Origin.lines: Vec<u32>`: for each line of the parsed text, the byte offset in `source` where that line's text starts; omitted on the wire when empty.
- A span end at text offset `o` on text line `i` (line `i` starting at text offset `s_i`) maps to `lines[i] + (o - s_i)`; each end maps on its own. Without `lines`, spans shift by `offset` as today.
- With non-empty `lines`, a diagnostic's `fixes` are dropped (fixes: lsdocs/lsdocs-apidoc#29).
- Fragments are linted only when they have an `origin`. Rules `final-newline`, `crlf` and `line-length` never run on fragments.
- Text whose source offsets are unknown or don't match is parsed without an origin (never linted, never misplaced).
- PRs: Tasks 1-4 add commits to the open phase-1 PRs (lsdocs/lsdocs-protocol#44, lsdocs/lsdocs-plugin-sdk#59, lsdocs/lsdocs-rst#70); Tasks 5-6 replace the content of lsdocs/lsdocs-apidoc#28 (branch `fix/skip-lint-in-doc-comments`, rename the PR). Tasks 7-10 are new PRs, one at a time, each opened only after the previous one merges. Never merged by the implementer.
- Repo conventions: Conventional Commits; LF; ASCII-only comments and docs; `missing_docs`; no `unwrap`/`expect`/`panic` outside tests; `nur ci` before each commit (Python step by hand if the uv trampoline fails); cross-repo builds via `nur link`; Cargo.lock with links is never committed.

## Review Focus

- CRLF source files: the extractor strips `\r`; offsets must still point at each line's text, and a finding at a line's end must not land on the `\r` (test `crlf_source_lines_map`, Task 2; `docs_lines_point_at_docs_text` per extractor).
- Multi-byte UTF-8 before or inside a doc comment: offsets are bytes; mapping never splits a character (test `multibyte_lines_map`, Task 2).
- A docstring piece the splitter rewrapped or reformatted so its lines aren't verbatim in the comment: no origin, no lint, no misplaced finding (test `rewrapped_piece_is_not_located`, Task 5).
- The same doc text on two items (inherited or copied docs): each parse gets its own origin, findings appear at both places, not one (test `same_text_two_places`, Task 6).
- A span ending exactly at the end of the text or of a line (`o == text.len()`, or at a `\n`): maps without panic to the end of that line's text (test `span_at_text_end_maps`, Task 2).

---

### Task 1: `Origin.lines`

**Repository:** lsdocs-protocol, branch `feat/diagnostic-fixes` (PR #44).

**Files:** Modify `crates/protocol/src/lib.rs` (`Origin`), `spec/wire.md` (Origin section: the map and the mapping rule); regenerate schemas with `nur gen` (no fixture change).

**Interfaces:** Produces `Origin { source: String, offset: u32, lines: Vec<u32> }` with `#[serde(default, skip_serializing_if = "Vec::is_empty")]` on `lines`.

- [ ] **Step 1: Failing test** `origin_lines_round_trip`: `Origin { source: "a.py".into(), offset: 0, lines: vec![10, 25] }` round-trips through msgpack; `Origin { source: "a.py".into(), offset: 3, lines: vec![] }` serializes to JSON `{"source":"a.py","offset":3}`.
- [ ] **Step 2:** `cargo test -p lsdocs-protocol origin_lines` -- Expected: compile error (no field `lines`).
- [ ] **Step 3:** Add the field; `nur gen`; wire.md paragraph.
- [ ] **Step 4:** `nur ci` -- Expected: exit 0.
- [ ] **Step 5:** Commit `feat!: origins map lines of fragment text`; push to PR #44; add a line to its body.

### Task 2: plugin-sdk maps spans through the line map

**Repository:** lsdocs-plugin-sdk, branch `feat/diagnostic-fixes` (PR #59); link the local protocol.

**Files:** Modify `crates/plugin-sdk/src/fragment.rs` (`apply_origin`, a new mapping helper, tests); doc comment of `finish`.

**Interfaces:**
- Consumes `Origin.lines` (Task 1).
- Produces `pub fn map_offset(text: &str, lines: &[u32], at: u32) -> Option<u32>` in `fragment` (None when `lines` has fewer entries than the text has lines, or `at > text.len()`); `apply_origin` uses it for both span ends when `origin.lines` is non-empty (a diagnostic whose span can't be mapped loses its span but keeps `source`), clears `fixes` then, and keeps today's `offset` shift otherwise. Needs `params.text` (already in `finish`'s `params`).

- [ ] **Step 1: Failing tests** in `fragment.rs`:
  - `line_map_moves_spans`: text `"ab\ncd\n"`, `lines: vec![100, 200]`, a diagnostic at 4..5 (`d`) -> 201..202; source becomes the origin's; a fix on it is dropped.
  - `span_crossing_lines_maps_both_ends`: 1..4 -> 101..201.
  - `span_at_text_end_maps`: text `"ab"`, lines `[7]`, span 2..2 -> 9..9; text `"ab\n"`, lines `[7]`, span 3..3 -> 9..9 (an offset past the last mapped line maps to the end of that line's text).
  - `crlf_source_lines_map`: text `"ab\ncd"` (extractor stripped `\r`), lines `[0, 4]` (source `"ab\r\ncd"`), span 3..5 -> 4..6.
  - `multibyte_lines_map`: text `"\u{e9}x\ny"`, lines `[10, 20]`, span 2..3 (`x`) -> 12..13.
  - `offset_only_keeps_fixes`: no `lines`, offset 100 -> spans shift as before and the fix's edits shift too (existing behavior from phase 1 stays).
- [ ] **Step 2:** `cargo test -p lsdocs-plugin-sdk fragment` -- Expected: FAIL.
- [ ] **Step 3:** Implement `map_offset` (line starts from the text's `\n` positions) and the `apply_origin` change.
- [ ] **Step 4:** `cargo test -p lsdocs-plugin-sdk` and `nur ci` (bindings by hand if needed) -- Expected: pass.
- [ ] **Step 5:** Commit `feat: map fragment spans through origin lines`; push to PR #59.

### Task 3: rst-linter skips whole-file rules in fragments

**Repository:** lsdocs-rst, branch `feat/rst-linter` (PR #70).

**Files:** Modify `crates/rst-linter/src/lib.rs`, `rules/mod.rs` (trait), `rules/hygiene.rs` (three rules), README (rules table: a column or note for fragments).

**Interfaces:**
- Produces `pub fn lint_fragment(source: &str, doc: &Element, config: &Config) -> Vec<Finding>` (same as `lint` but skipping whole-file rules) and on `Rule`: `fn whole_file(&self) -> bool { false }`, overridden to `true` by `FinalNewline`, `Crlf`, `LineLength`.

- [ ] **Step 1: Failing test** `fragments_skip_whole_file_rules` in `lib.rs` tests: `lint_fragment("x  \r\nmore", ..)` reports `trailing-whitespace` only (no `crlf`, no `final-newline`); a 100-character line gives no `line-length`.
- [ ] **Step 2:** `cargo test -p rst-linter fragments_skip` -- Expected: compile error.
- [ ] **Step 3:** Implement (shared private fn with a `fragment: bool`).
- [ ] **Step 4:** `cargo test -p rst-linter`; clippy -- Expected: pass.
- [ ] **Step 5:** Commit `feat(rst-linter): lint fragments without whole-file rules`.

### Task 4: parser-rst lints fragments with an origin

**Repository:** lsdocs-rst, same branch; link local protocol and plugin-sdk.

**Files:** Modify `crates/parser-rst/src/lib.rs` (`Rst::parse` config choice, `parse_configured` call), `src/lint.rs` (`lint` takes `fragment: bool`), `src/lint_tests.rs`, `crates/parser-rst/README.md` (Linting section: fragments with an origin are linted, without whole-file rules; findings in text with a line map carry no fixes), root README Known limitations (drop "fragments are not linted"; add "doc-comment findings carry no fixes (lsdocs/lsdocs-apidoc#29)").

**Interfaces:**
- Consumes `lint_fragment` (Task 3), `Origin.lines` (Task 1), the sdk mapping (Task 2, applied by `fragment::finish`).
- Config for a fragment: `lint::config(root, source_dir, &origin.source)` (absolute `origin.source` works because `Path::join` with an absolute path yields it).

- [ ] **Step 1: Failing tests** in `lint_tests.rs` (extend the `parse` helper with an `origin: Option<Origin>` argument):
  - `fragment_with_origin_is_linted`: fragment `"Text  \n"`, origin `{ source: "page.md", offset: 100 }` -> one `trailing-whitespace` lint diagnostic, source `page.md`, span 104..106, one fix shifted to 104..106.
  - `fragment_with_line_map_has_no_fixes`: fragment `"a\nText  \n"`, origin `{ source: "m.py", lines: [10, 50] }` -> span 54..56, `fixes` empty.
  - `fragment_without_origin_is_not_linted`: as today's `fragments_are_not_linted` (keep it).
  - `fragment_skips_final_newline`: fragment `"Text"` with origin -> no `final-newline`.
- [ ] **Step 2:** Run -- Expected: FAIL.
- [ ] **Step 3:** Implement: lint when `params.fragment.is_none() || params.origin.is_some()`; whole documents use `lint`, fragments `lint_fragment`; config source is `origin.source` when present.
- [ ] **Step 4:** `nur ci` (Python by hand) -- Expected: pass.
- [ ] **Step 5:** Commit `feat(parser-rst): lint fragments that have an origin`; push to PR #70.

### Task 5: apidoc records and locates doc comment lines

**Repository:** lsdocs-apidoc, branch `fix/skip-lint-in-doc-comments` (PR #28); link protocol and plugin-sdk.

**Files:** Modify `crates/apidoc/src/model.rs` (`Item.docs_lines`), `crates/apidoc/src/docstring.rs` (new `locate`), their tests; model schema/fixtures if the crate generates any (`nur gen` if listed in its nurfile).

**Interfaces:**
- Produces on `Item`: `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub docs_lines: Vec<u32>`: byte offset in `location.file` where each line of `docs` starts (empty: unknown).
- Produces `pub fn locate(docs: &str, docs_lines: &[u32], piece: &str) -> Vec<u32>` in `docstring`: the offset of each line of `piece` in the source, found by matching each piece line, in order, as a substring of a not-yet-used line of `docs` (offset = `docs_lines[k]` + byte position in that line); empty if `docs_lines.len()` differs from the number of lines of `docs` or any piece line isn't found. Blank piece lines take the offset of the next docs line in order.

- [ ] **Step 1: Failing tests** in `docstring.rs`:
  - `locate_body_and_param`: docs `"Sum two numbers.\n\nArgs:\n    x (int): the first\n        and more.\n"`, lines `[4, 25, 30, 40, 70]` (any increasing values); Google-style `parse`; `locate(.., &docs.body)` -> `[4]`; `locate(.., &docs.params[0].text)` -> offsets of `"the first"` (40 + 13) and `"and more."` (70 + 8).
  - `rewrapped_piece_is_not_located`: a piece `"the first and more."` (joined) -> `[]`.
  - `mismatched_line_count_is_unknown`: `docs_lines` of the wrong length -> `[]`.
- [ ] **Step 2:** `cargo test -p lsdocs-apidoc locate` -- Expected: FAIL.
- [ ] **Step 3:** Implement the field and `locate`.
- [ ] **Step 4:** `cargo test -p lsdocs-apidoc` -- Expected: pass.
- [ ] **Step 5:** Commit `feat(apidoc): record and locate doc comment lines`.

### Task 6: apidoc parses doc comments as located fragments

**Repository:** lsdocs-apidoc, same branch.

**Files:** Modify `crates/apidoc-plugin/src/render.rs` (`parse_docs`, `Parsed`, the diagnostics loop; remove the phase-1 `!d.lint` filter); tests next to it (follow the crate's existing test layout).

**Interfaces:**
- Consumes `Item.docs_lines`, `docstring::locate` (Task 5); `Context::host_parse(HostParseParams { extension/parser as `ctx.parse` sets them today, source: page, text, fragment: Some(Fragment { context: FragmentContext::Block }), origin })`.
- Origin per piece: `Some(Origin { source, offset: 0, lines })` when `locate` is non-empty and the item has a `location`, with `source` = `location.file` made absolute against the project root (`ctx.project().root`) unless already absolute, `/` separators; else `None`.
- `Parsed` is keyed by `(text, Option<Origin>)` (or an equivalent key including the source file and first offset) so the same text at two places is parsed twice.
- Diagnostics from each parse are pushed unchanged onto the renderer's `diagnostics` (the `in a doc comment:` rewording goes), except that one with no `source` gets `source: Some(page)`.

- [ ] **Step 1: Failing tests** (stub parser through `lsdocs_plugin_sdk::testing::context_with_parsers`, as lsdocs-rst's `foreign_tests.rs` does; the stub records the params it got and returns one `lint: true` diagnostic at text span 0..1 after calling `fragment::finish`):
  - `doc_pieces_are_located_fragments`: an item with docs `"Hello."`, `location.file = "pkg/m.py"`, `docs_lines = [42]` -> the stub saw `fragment = Block` and `origin.lines == [42]`, source absolute ending in `pkg/m.py`; the renderer's diagnostics hold a `lint: true` diagnostic with span 42..43 and that source.
  - `unlocated_docs_have_no_origin`: same item with `docs_lines = []` -> stub saw `origin == None`.
  - `same_text_two_places`: two items with docs `"Hello."` at lines `[42]` and `[90]` -> the stub was called twice and diagnostics hold spans 42..43 and 90..91.
- [ ] **Step 2:** Run -- Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `nur ci` -- Expected: exit 0.
- [ ] **Step 5:** Commit `feat(apidoc): parse doc comments as located fragments`; push; retitle PR #28 to that and rewrite its body (it now replaces the filter).

### Tasks 7-10: extractors fill `docs_lines`

One task and one PR each, in this order, each opened only after the previous merges and after PR #28 merges: **7** lsdocs-apidoc-python (`crates/apidoc-python/src/extract.rs`: `docstring()` and the attribute-docstring paths at the `item.docs =` sites), **8** lsdocs-apidoc-rust (`extract.rs:107`), **9** lsdocs-apidoc-typescript (`extract.rs:216`, `:345`), **10** lsdocs-apidoc-clang (`extract.rs:185`, `:260`, `:306`, and `text::strip`).

**Interfaces:** Consume `Item.docs_lines` (Task 5). Each extractor sets `docs_lines` wherever it sets `docs`, computed while stripping comment markers and indentation (the offset of the first kept byte of each line), and leaves it empty where its processing rewrites text (e.g. TypeScript's `strip_module_tags`, Python's `inspect.cleandoc`-style first-line handling if it moves text across lines).

- [ ] **Step 1: Failing test** `docs_lines_point_at_docs_text` in each extractor's tests: extract a fixture with a multi-line doc comment (with indentation, a blank line, and the language's markers; for Python a `\r\n` variant too); for every item with non-empty `docs_lines`, assert `docs_lines.len() == docs.lines().count()` and, for each line `l` at index `i`, `source[docs_lines[i] as usize..].starts_with(l)`; and that at least one item has non-empty `docs_lines`.
- [ ] **Step 2:** Run -- Expected: FAIL.
- [ ] **Step 3:** Implement at the listed sites.
- [ ] **Step 4:** `nur ci` -- Expected: exit 0.
- [ ] **Step 5:** Commit `feat: record doc comment line offsets`; open the PR (needs lsdocs/lsdocs-apidoc#28).

### Task 11: end to end in lsdocs

**Repository:** lsdocs, branch `feat/lint-diagnostics` (PR #60), after Task 7's PR merges.

**Files:** Modify `crates/cli/tests/build.rs` (one test); bump with `nur bump` for the merged repos.

- [ ] **Step 1: Failing test** `docstring_lint_findings_point_into_python_files`: a project with an apidoc-python module whose docstring line ends in two spaces; build with `CI=1` -> stderr has a line starting `info[trailing-whitespace]:` naming the `.py` file at the docstring's line and column; exit code 0; with `-W` still 0.
- [ ] **Step 2:** Run -- Expected: FAIL (no such line: the pinned apidoc-python records no `docs_lines`).
- [ ] **Step 3:** `nur bump` the merged repos.
- [ ] **Step 4:** `nur ci` -- Expected: exit 0.
- [ ] **Step 5:** Commit `test: doc comment lint findings point into source files`; push to PR #60.
