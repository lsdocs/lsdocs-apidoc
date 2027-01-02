# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/lsdocs/lsdocs-apidoc/compare/lsdocs-apidoc/v0.1.0...lsdocs-apidoc/v0.2.0) - 2027-01-02

### Added

- code blocks without a language are in the API's ([#118](https://github.com/lsdocs/lsdocs-apidoc/pull/118))
- a doc comment may be from another file than its item ([#105](https://github.com/lsdocs/lsdocs-apidoc/pull/105))
- names as a language writes them ([#85](https://github.com/lsdocs/lsdocs-apidoc/pull/85))
- links in signatures follow imports ([#83](https://github.com/lsdocs/lsdocs-apidoc/pull/83))
- links in signatures ([#82](https://github.com/lsdocs/lsdocs-apidoc/pull/82))
- names with template arguments ([#80](https://github.com/lsdocs/lsdocs-apidoc/pull/80))
- names in doc comments that may be references, and references to labels ([#75](https://github.com/lsdocs/lsdocs-apidoc/pull/75))
- show the comment of every overload ([#74](https://github.com/lsdocs/lsdocs-apidoc/pull/74))
- generate API pages ([#67](https://github.com/lsdocs/lsdocs-apidoc/pull/67))
- locate warnings in doc comments and index generated pages ([#64](https://github.com/lsdocs/lsdocs-apidoc/pull/64))
- re-exports as names of their items ([#61](https://github.com/lsdocs/lsdocs-apidoc/pull/61))
- copy the documentation of other items ([#58](https://github.com/lsdocs/lsdocs-apidoc/pull/58))
- [**breaking**] doc styles for Doxygen and JSDoc ([#53](https://github.com/lsdocs/lsdocs-apidoc/pull/53))
- [**breaking**] groups of items, placed by auto-group ([#51](https://github.com/lsdocs/lsdocs-apidoc/pull/51))
- [**breaking**] read doc comments by their markup's parser alone ([#50](https://github.com/lsdocs/lsdocs-apidoc/pull/50))
- [**breaking**] directives-first apidoc: no generated pages, background extraction, per-path doc syntax ([#45](https://github.com/lsdocs/lsdocs-apidoc/pull/45))
- [**breaking**] domain vocabularies, language families, link-roles and fallback domains ([#35](https://github.com/lsdocs/lsdocs-apidoc/pull/35))
- report doc comment lint findings in their source files ([#28](https://github.com/lsdocs/lsdocs-apidoc/pull/28))
- [**breaking**] unresolved references stay as PendingReference; items are ObjectTargets ([#16](https://github.com/lsdocs/lsdocs-apidoc/pull/16))

### Fixed

- a comment from a file without settings is read as its item's own ([#106](https://github.com/lsdocs/lsdocs-apidoc/pull/106))
- names in classes and places of "See also" ([#88](https://github.com/lsdocs/lsdocs-apidoc/pull/88))
- doc comments that copy others keep the places of their own text ([#84](https://github.com/lsdocs/lsdocs-apidoc/pull/84))
- own anchors for items of one name, and faster references ([#66](https://github.com/lsdocs/lsdocs-apidoc/pull/66))
- read more of Doxygen's and JSDoc's tags as they do ([#57](https://github.com/lsdocs/lsdocs-apidoc/pull/57))
- group tags after code, [inout], and repeated tags ([#54](https://github.com/lsdocs/lsdocs-apidoc/pull/54))
- read group tags after list item code, and on any overload ([#52](https://github.com/lsdocs/lsdocs-apidoc/pull/52))
- Sphinx field lists end where docutils ends them ([#48](https://github.com/lsdocs/lsdocs-apidoc/pull/48))
- map a doc comment's trailing whitespace to its source ([#47](https://github.com/lsdocs/lsdocs-apidoc/pull/47))
- macro links show no () ([#42](https://github.com/lsdocs/lsdocs-apidoc/pull/42))
- a name part holding a separator is found by its whole name ([#41](https://github.com/lsdocs/lsdocs-apidoc/pull/41))
- doc comment findings once, as warnings, never misplaced ([#30](https://github.com/lsdocs/lsdocs-apidoc/pull/30))

### Other

- long doc comments are located in the source faster ([#73](https://github.com/lsdocs/lsdocs-apidoc/pull/73))

## [0.1.0](https://github.com/lsdocs/lsdocs-apidoc/releases/tag/lsdocs-apidoc/v0.1.0) - 2026-11-22

### Added

- release automation ([#3](https://github.com/lsdocs/lsdocs-apidoc/pull/3))
- *(apidoc-rust)* Rust API documentation from rustdoc's JSON (Phase 12c)
- *(apidoc)* the API documentation framework (Phase 12b)
