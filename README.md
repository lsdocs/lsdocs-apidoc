# lsdocs-apidoc

Part of [lsdocs](https://github.com/lsdocs), a documentation processor
built on an LSP-style protocol, whose parsers, transformers and renderers
are plugins.

The API documentation framework:

| Path | What |
|---|---|
| `crates/apidoc` | `lsdocs-apidoc`: a standalone model of API documentation (items, signatures, docstring sections and styles, name resolution). Depends on nothing of lsdocs; keep it that way. |
| `crates/apidoc-plugin` | `lsdocs-apidoc-plugin`: the lsdocs side. A language package implements its `Language` trait (or `Family`, for languages that live together in source, such as C and C++, in one plugin); it generates pages, declares the domains' directives and roles, and resolves references. |

The language packages are lsdocs-apidoc-python, -typescript, -rust and
-clang.

The plugin's settings and output are described in the lsdocs
documentation (https://lsdocs.github.io, "API documentation").

## Known limitations

- The domains `std` and `rst` have no extractors: their directives and
  roles (`option`, `envvar`, `productionlist`, `rst:directive`, ...) are
  sphinx-addons', as Sphinx adds them to every build (`py`, `c`, `cpp`,
  `ts`, `rs` come with their language packages).
- One page per module; no page per item.
- Hook declarations (`apidoc-plugin`): `apply` writes every node kind
  (`{"node": "*"}`), since the auto directives insert doc comments parsed by the project's parsers, which
  can hold any node kind.
  It runs in `edit`, after every language plugin's `generate` (in the
  `generate` stage), so a role may name an item another language plugin
  documents. It writes the roles, directives, links, pending references
  and object targets that sphinx-addons, transform-links and ext-ref read,
  so it runs early in `edit` (priority 300), before them; a plugin at the
  same priority (sphinx-addons' `apply`) runs in config order.
- `collect` (priority 300) and `generate` (500) run in the `generate`
  stage, before every `draft` and `edit` hook: `collect` sees a page as
  parsed, so an object directive another plugin would remove in `edit`
  (inside a false sphinx `only`, say) is still indexed. Every `collect`
  runs before any `generate`, so object directives in pages other
  plugins generate are not indexed (the legacy plugin indexed those of
  generators listed before it).
- Two configured instances of one language plugin clash at startup:
  their directive and role definitions clash, and the collections
  `apidoc-<domain>-described` and `apidoc-<domain>-index`, named by
  domain, mix both instances' entries. The node kinds `custom:api-item` and
  `custom:api-kind` are shared by every language plugin, so each defines
  them as an override (the host logs which one wins at `info`).
- Roles resolve in `apply` against the plugin's own index (scoped, then
  as the end of a qualified name); only what it does not find becomes a
  `pending_reference` for transform-links' `link-targets` lookup, which
  matches whole names only. `generate` writes a `link-targets` entry for
  every item (kind: `ItemKind::objtype`), so other plugins' references
  find them.
- Problems the parser finds in a doc comment (lint findings among them)
  point into the source file only for the parts of it
  `docstring::locate` finds there line by line: an extractor must record
  `Item::docs_lines`, and a parameter description the docstring parser
  reflowed is not found. Elsewhere they are reported without a place,
  lint findings not at all. Findings in doc comments carry no fixes yet
  (#29).

## TODO

- [ ] A page per item, for large APIs (the user's choice).
