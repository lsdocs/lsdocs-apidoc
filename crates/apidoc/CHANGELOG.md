# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/lsdocs/lsdocs-apidoc/compare/lsdocs-apidoc/v0.1.0...lsdocs-apidoc/v0.2.0) - 2026-12-19

### Added

- [**breaking**] domain vocabularies, language families, link-roles and fallback domains ([#35](https://github.com/lsdocs/lsdocs-apidoc/pull/35))
- report doc comment lint findings in their source files ([#28](https://github.com/lsdocs/lsdocs-apidoc/pull/28))
- [**breaking**] unresolved references stay as PendingReference; items are ObjectTargets ([#16](https://github.com/lsdocs/lsdocs-apidoc/pull/16))

### Fixed

- macro links show no () ([#42](https://github.com/lsdocs/lsdocs-apidoc/pull/42))
- a name part holding a separator is found by its whole name ([#41](https://github.com/lsdocs/lsdocs-apidoc/pull/41))
- doc comment findings once, as warnings, never misplaced ([#30](https://github.com/lsdocs/lsdocs-apidoc/pull/30))

## [0.1.0](https://github.com/lsdocs/lsdocs-apidoc/releases/tag/lsdocs-apidoc/v0.1.0) - 2026-11-22

### Added

- release automation ([#3](https://github.com/lsdocs/lsdocs-apidoc/pull/3))
- *(apidoc-rust)* Rust API documentation from rustdoc's JSON (Phase 12c)
- *(apidoc)* the API documentation framework (Phase 12b)
