# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/lsdocs/lsdocs-apidoc/compare/lsdocs-apidoc-plugin/v0.1.0...lsdocs-apidoc-plugin/v0.2.0) - 2026-12-19

### Added

- [**breaking**] domain vocabularies, language families, link-roles and fallback domains ([#35](https://github.com/lsdocs/lsdocs-apidoc/pull/35))
- descriptions for the declared directives and roles ([#33](https://github.com/lsdocs/lsdocs-apidoc/pull/33))
- report doc comment lint findings in their source files ([#28](https://github.com/lsdocs/lsdocs-apidoc/pull/28))
- [**breaking**] collect and generate run in the generate stage ([#26](https://github.com/lsdocs/lsdocs-apidoc/pull/26))
- [**breaking**] collect and generate run in draft, apply in edit ([#25](https://github.com/lsdocs/lsdocs-apidoc/pull/25))
- [**breaking**] unresolved references stay as PendingReference; items are ObjectTargets ([#16](https://github.com/lsdocs/lsdocs-apidoc/pull/16))
- *(apidoc-plugin)* [**breaking**] protocol 1.0-rc.1, root from the project ([#14](https://github.com/lsdocs/lsdocs-apidoc/pull/14))

### Fixed

- macro links show no () ([#42](https://github.com/lsdocs/lsdocs-apidoc/pull/42))
- a name part holding a separator is found by its whole name ([#41](https://github.com/lsdocs/lsdocs-apidoc/pull/41))
- the title setting names the index page ([#39](https://github.com/lsdocs/lsdocs-apidoc/pull/39))
- () only for roles that name callables ([#38](https://github.com/lsdocs/lsdocs-apidoc/pull/38))
- () follows the target's kind; no pages for empty domains ([#37](https://github.com/lsdocs/lsdocs-apidoc/pull/37))
- doc comment origins use forward slashes ([#32](https://github.com/lsdocs/lsdocs-apidoc/pull/32))
- doc comment findings once, as warnings, never misplaced ([#30](https://github.com/lsdocs/lsdocs-apidoc/pull/30))

### Other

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
