# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/lsdocs/lsdocs-apidoc/compare/lsdocs-apidoc-plugin/v0.1.0...lsdocs-apidoc-plugin/v0.2.0) - 2027-01-02

### Added

- code blocks without a language are in the API's ([#118](https://github.com/lsdocs/lsdocs-apidoc/pull/118))
- build with the protocol that has formats ([#116](https://github.com/lsdocs/lsdocs-apidoc/pull/116))
- leave the titles of admonitions to the renderer ([#115](https://github.com/lsdocs/lsdocs-apidoc/pull/115))
- [**breaking**] find an item's own name where scopes and keywords have it too ([#112](https://github.com/lsdocs/lsdocs-apidoc/pull/112))
- mark the parts of an API item ([#110](https://github.com/lsdocs/lsdocs-apidoc/pull/110))
- a doc comment may be from another file than its item ([#105](https://github.com/lsdocs/lsdocs-apidoc/pull/105))
- show the title and text of a group in auto-group ([#99](https://github.com/lsdocs/lsdocs-apidoc/pull/99))
- a language says which links show parentheses ([#90](https://github.com/lsdocs/lsdocs-apidoc/pull/90))
- names as a language writes them ([#85](https://github.com/lsdocs/lsdocs-apidoc/pull/85))
- links in signatures follow imports ([#83](https://github.com/lsdocs/lsdocs-apidoc/pull/83))
- links in signatures ([#82](https://github.com/lsdocs/lsdocs-apidoc/pull/82))
- names with template arguments ([#80](https://github.com/lsdocs/lsdocs-apidoc/pull/80))
- [**breaking**] doc comments keep their place in the source file ([#78](https://github.com/lsdocs/lsdocs-apidoc/pull/78))
- images of doc comments from image_root or anywhere on disk ([#77](https://github.com/lsdocs/lsdocs-apidoc/pull/77))
- auto directives for headers, and their comments on generated pages ([#76](https://github.com/lsdocs/lsdocs-apidoc/pull/76))
- names in doc comments that may be references, and references to labels ([#75](https://github.com/lsdocs/lsdocs-apidoc/pull/75))
- show the comment of every overload ([#74](https://github.com/lsdocs/lsdocs-apidoc/pull/74))
- generate API pages ([#67](https://github.com/lsdocs/lsdocs-apidoc/pull/67))
- dialect presets, summaries and defaults for the auto directives ([#65](https://github.com/lsdocs/lsdocs-apidoc/pull/65))
- locate warnings in doc comments and index generated pages ([#64](https://github.com/lsdocs/lsdocs-apidoc/pull/64))
- re-exports as names of their items ([#61](https://github.com/lsdocs/lsdocs-apidoc/pull/61))
- copy the documentation of other items ([#58](https://github.com/lsdocs/lsdocs-apidoc/pull/58))
- [**breaking**] doc styles for Doxygen and JSDoc ([#53](https://github.com/lsdocs/lsdocs-apidoc/pull/53))
- [**breaking**] groups of items, placed by auto-group ([#51](https://github.com/lsdocs/lsdocs-apidoc/pull/51))
- [**breaking**] read doc comments by their markup's parser alone ([#50](https://github.com/lsdocs/lsdocs-apidoc/pull/50))
- [**breaking**] place doc comments in draft ([#49](https://github.com/lsdocs/lsdocs-apidoc/pull/49))
- [**breaking**] directives-first apidoc: no generated pages, background extraction, per-path doc syntax ([#45](https://github.com/lsdocs/lsdocs-apidoc/pull/45))
- [**breaking**] domain vocabularies, language families, link-roles and fallback domains ([#35](https://github.com/lsdocs/lsdocs-apidoc/pull/35))
- descriptions for the declared directives and roles ([#33](https://github.com/lsdocs/lsdocs-apidoc/pull/33))
- report doc comment lint findings in their source files ([#28](https://github.com/lsdocs/lsdocs-apidoc/pull/28))
- [**breaking**] collect and generate run in the generate stage ([#26](https://github.com/lsdocs/lsdocs-apidoc/pull/26))
- [**breaking**] collect and generate run in draft, apply in edit ([#25](https://github.com/lsdocs/lsdocs-apidoc/pull/25))
- [**breaking**] unresolved references stay as PendingReference; items are ObjectTargets ([#16](https://github.com/lsdocs/lsdocs-apidoc/pull/16))
- *(apidoc-plugin)* [**breaking**] protocol 1.0-rc.1, root from the project ([#14](https://github.com/lsdocs/lsdocs-apidoc/pull/14))

### Fixed

- an item's name is not the same word in brackets before it ([#114](https://github.com/lsdocs/lsdocs-apidoc/pull/114))
- a comment from a file without settings is read as its item's own ([#106](https://github.com/lsdocs/lsdocs-apidoc/pull/106))
- *(plugin)* a role of methods finds a property by its getter ([#103](https://github.com/lsdocs/lsdocs-apidoc/pull/103))
- roles by kind, in other domains and by name ([#102](https://github.com/lsdocs/lsdocs-apidoc/pull/102))
- tell items of one name apart ([#91](https://github.com/lsdocs/lsdocs-apidoc/pull/91))
- a re-export in a class is only a name ([#89](https://github.com/lsdocs/lsdocs-apidoc/pull/89))
- names in classes and places of "See also" ([#88](https://github.com/lsdocs/lsdocs-apidoc/pull/88))
- doc comments that copy others keep the places of their own text ([#84](https://github.com/lsdocs/lsdocs-apidoc/pull/84))
- small gaps of generated API pages ([#71](https://github.com/lsdocs/lsdocs-apidoc/pull/71))
- generated pages below a toctree, and parsers without directives ([#70](https://github.com/lsdocs/lsdocs-apidoc/pull/70))
- own anchors for items of one name, and faster references ([#66](https://github.com/lsdocs/lsdocs-apidoc/pull/66))
- read more of Doxygen's and JSDoc's tags as they do ([#57](https://github.com/lsdocs/lsdocs-apidoc/pull/57))
- read group tags after list item code, and on any overload ([#52](https://github.com/lsdocs/lsdocs-apidoc/pull/52))
- macro links show no () ([#42](https://github.com/lsdocs/lsdocs-apidoc/pull/42))
- a name part holding a separator is found by its whole name ([#41](https://github.com/lsdocs/lsdocs-apidoc/pull/41))
- the title setting names the index page ([#39](https://github.com/lsdocs/lsdocs-apidoc/pull/39))
- () only for roles that name callables ([#38](https://github.com/lsdocs/lsdocs-apidoc/pull/38))
- () follows the target's kind; no pages for empty domains ([#37](https://github.com/lsdocs/lsdocs-apidoc/pull/37))
- doc comment origins use forward slashes ([#32](https://github.com/lsdocs/lsdocs-apidoc/pull/32))
- doc comment findings once, as warnings, never misplaced ([#30](https://github.com/lsdocs/lsdocs-apidoc/pull/30))

### Other

- bump lsdocs-plugin-sdk (protocol 0.10.1) ([#81](https://github.com/lsdocs/lsdocs-apidoc/pull/81))
- [**breaking**] collections and typed syntax items ([#24](https://github.com/lsdocs/lsdocs-apidoc/pull/24))
- *(apidoc-plugin)* declare hooks ([#19](https://github.com/lsdocs/lsdocs-apidoc/pull/19))
- parse with lsdocs-parser-markdown's myst dialect ([#12](https://github.com/lsdocs/lsdocs-apidoc/pull/12))

## [0.1.0](https://github.com/lsdocs/lsdocs-apidoc/releases/tag/lsdocs-apidoc-plugin/v0.1.0) - 2026-11-22

### Added

- release automation ([#3](https://github.com/lsdocs/lsdocs-apidoc/pull/3))
- *(apidoc-plugin)* reject unknown settings
- *(host)* plugin settings in .config/ (Phase 13)
- *(apidoc-rust)* Rust API documentation from rustdoc's JSON (Phase 12c)
- *(apidoc-python)* Python API documentation (Phase 12c)
- *(apidoc)* the API documentation framework (Phase 12b)

### Fixed

- settings of the wrong kind are errors; stale options wording

### Other

- plugin settings in .config/
- *(protocol)* rename pipeline methods (Phase 13)
