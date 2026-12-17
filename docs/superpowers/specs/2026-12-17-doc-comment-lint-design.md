# Linting doc comments where they are

## Intent

rst-linter (lsdocs/lsdocs-rst#34) lints every reStructuredText document
in a build. Doc comments are reStructuredText too (or Markdown), but
apidoc hands them to the parser as text with their comment markers and
indentation removed, split into pieces, and with no record of where
that text sits in the source file. Today the findings are dropped
(lsdocs/lsdocs-apidoc#28) so they don't become build warnings. They
should instead be reported at their exact place in the source file,
like any other finding.

Goals:
- A finding in a doc comment names the source file (`foo.py`) and the
  span of the offending text in it.
- No finding is reported at a wrong place: text whose place isn't known
  is not linted.
- Markdown `eval-rst` blocks get linted the same way.

Non-goals (this round):
- Fixes for findings in doc comments. Their edits would have to put
  comment markers (`///`, `*`) and indentation back; that follows soon,
  tracked in its own issue. Findings in fragments carry no fixes.
- Whole-file rules in fragments (`final-newline`, `crlf`,
  `line-length`): a fragment is not a file, and its lines are not the
  source's lines.

## Approaches

1. **A line map on `Origin` (chosen).** `Origin` gains `lines`: for each
   line of the parsed text, the byte offset in `source` where that
   line's text starts (after the stripped marker and indentation). A
   span inside one line maps to `lines[i] + column`. Extractors know
   where each comment line is when they strip it, so recording the
   offsets is cheap, and the map covers every comment syntax.
2. Per-line `(offset, indent)` pairs. The same information, but more
   fields for no gain.
3. apidoc re-reads the source files to find the comments. That
   duplicates each extractor's lexer, in apidoc, for four languages.

## Design

**Protocol.** `Origin { source, offset, lines: Vec<u32> }`, with
`lines` omitted when empty. With `lines`, a diagnostic span from text
offset `a` to `b` maps each end on its own: find the line `i` holding
it, then `lines[i] + (offset - start of line i in the text)`. Without
`lines`, `offset` shifts spans as today (contiguous text, such as an
`eval-rst` block).

**plugin-sdk.** `fragment::finish` applies the map to each diagnostic's
span and drops a diagnostic's `fixes` when `lines` is non-empty (edits
can't be translated yet).

**rst-linter.** `lint` takes whether the text is a fragment; rules
declare whether they apply to fragments. `final-newline`, `crlf` and
`line-length` don't; the rest do.

**parser-rst.** Lints a fragment only when it has an `origin` (with or
without `lines`), so every finding can be placed. Its config is the
cascade for `origin.source`. Fragments without an origin are not
linted.

**apidoc.**
- The model records where a doc comment's lines start: `Item` gains
  `docs_lines: Vec<u32>`, the byte offset in `location.file` of each
  line of `docs` (empty when the extractor doesn't know).
- `docstring::parse` keeps, for each piece (summary, each param,
  returns...), the offsets of its lines, so a piece that starts
  mid-line (`x (int): text`) maps from `text`.
- Each piece is parsed as a block fragment with
  `Origin { source: location.file, lines }`, or with no origin when
  the offsets are unknown.
- apidoc returns the parse's diagnostics as diagnostics, not as
  `in a doc comment: ...` warnings, so lint findings keep `lint: true`
  and every diagnostic points into the source file.
- Passing pieces as fragments also stops docinfo from eating a leading
  field list, which is right for doc comments anyway.
- lsdocs/lsdocs-apidoc#28's filter goes.

**Extractors** (Python, Rust, TypeScript, C) fill `docs_lines` as they
strip each comment line. They can land one at a time: until one does,
its doc comments are parsed without an origin and not linted.

## Order

protocol, plugin-sdk, rst-linter and parser-rst, apidoc core, then each
extractor. One PR at a time, in that order.

## Left to the builder

- Whether a span crossing a line boundary keeps both mapped ends (it
  does under the rule above) or narrows to its first line.
- How `docstring::parse` carries offsets: a parallel vector per piece
  or a small `Text { text, lines }` type.
