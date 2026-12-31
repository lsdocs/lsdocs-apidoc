# lsdocs-apidoc

Part of [lsdocs](https://github.com/lsdocs), a documentation processor
built on an LSP-style protocol, whose parsers, transformers and renderers
are plugins.

The API documentation framework:

| Path | What |
|---|---|
| `crates/apidoc` | `lsdocs-apidoc`: a standalone model of API documentation (items, signatures, docstring sections and styles, name resolution). Depends on nothing of lsdocs; keep it that way. |
| `crates/apidoc-plugin` | `lsdocs-apidoc-plugin`: the lsdocs side. A language package implements its `Language` trait (or `Family`, for languages that live together in source, such as C and C++, in one plugin); it extracts the items in the background (cached in the plugin's stash), places them in pages with the auto directives, generates pages that do if the project asks for them, declares the domains' directives and roles, and resolves references. |

The language packages are lsdocs-apidoc-python, -typescript, -rust and
-clang.

On a page, an item is a `custom` node, and so are its parts, for renderers
to tell them apart (the documentation of `crates/apidoc-plugin/src/lib.rs`
has them in full):

| Node | What | Attributes |
|---|---|---|
| `api-item` | An item: its `object_target`, if links go here, its signatures and what is below each. | `name`, `scope`, `item_kind`, `domain`, and `toc` with an `object_target` |
| `api-signature` | A `code_block` of one or more signatures. | `names`: where the item's own name is in it |
| `api-body` | What is below a signature: documentation and members. | |
| `api-field` | A titled part of the documentation, its title first. | `name`: `parameters`, `returns`, ... |

`toc` (`title`, `name`, `kind`) asks for the item to be in the page's table
of contents.

The plugin's settings and output are described in the lsdocs
documentation (https://lsdocs.github.io, "API documentation").

## Known limitations

- What a parser reports about a generated page names its template, not the
  line: Jinja does not say which line of a template a line of the result is
  from.
- The domains `std` and `rst` have no extractors: their directives and
  roles (`option`, `envvar`, `productionlist`, `rst:directive`, ...) are
  sphinx-addons', as Sphinx adds them to every build (`py`, `c`, `cpp`,
  `ts`, `rs` come with their language packages).
- Hook declarations (`apidoc-plugin`): `place` writes every node kind
  (`{"node": "*"}`), since the auto directives insert doc comments parsed
  by the project's parsers, which can hold any. It runs in `draft`
  (priority 500), so another plugin's hook that expands or collects what
  pages hold sees doc comments only if it runs after: later in `draft`, or
  in a later stage. A hook in `generate` does not.
- `apply` runs early in `edit` (priority 300), after every language
  plugin's `generate`, so a role may name an item another language plugin
  documents, and before transform-links and ext-ref, which read the links
  and pending references it writes.
- `collect` (priority 700) and `generate` (800) run late in the `generate`
  stage, after the hooks that generate pages (500) and those that expand
  or remove content (600), so object and auto directives in generated
  pages count, and those removed by then do not. Those in a page generated
  in a later stage (a late page) are not indexed, nor expanded after
  `place`.
- A node a doc comment brings to a page has its span in the source file,
  so any plugin's warning about it points there. What the framework writes
  itself (signatures, titles, types), and text whose place in the file is
  not known, has the span of the directive that placed the item.
- Directives of one language plugin inside a doc comment another one
  places are not indexed, and are expanded only if their plugin is
  configured after the other.
- Two configured instances of one language plugin clash at startup:
  their directive and role definitions clash, and the collections
  `apidoc-<domain>-described`, `apidoc-<domain>-placed` and
  `apidoc-<domain>-index`, named by domain, mix both instances' entries.
  The node kinds `custom:api-item`, `custom:api-signature`,
  `custom:api-body`, `custom:api-field`, `custom:api-scope` and
  `custom:api-mention` are shared by every language plugin, so each
  defines them as an override (the host logs which one wins at `info`).
- Roles resolve in `apply` against the plugin's own index (scoped, then
  as the end of a qualified name); only what it does not find becomes a
  `pending_reference` for transform-links' `link-targets` lookup, which
  matches whole names only. `generate` writes a `link-targets` entry for
  every item a page describes or places (kind: `ItemKind::objtype`), so
  other plugins' references find them; an item no page shows is no link
  target.
- Problems the parser finds in a doc comment (lint findings among them)
  point into the source file only for the parts of it
  `docstring::locate` finds there line by line: an extractor must record
  `Item::docs_map` (and `Item::docs_file`, for a comment from another file
  than its item, such as an inherited one), and a parameter description the docstring parser
  reflowed is not found. Elsewhere they are reported without a place,
  lint findings not at all. Findings in doc comments carry no fixes yet
  (#29).
- In a `jsdoc` comment, an example that is not fenced ends at a line
  starting with a decorator without parentheses (`@Injectable`): it reads
  as a tag.
- `generate` parses every placed doc comment and keeps the result in the
  index for `place`: every plugin process reading the index receives all
  of it.
- The language server does not rebuild when a source file is saved.
- Any change to the index re-runs `place` and `apply` on every page with the
  plugin's directives or roles.
- An in-process builtin is not sent `shutdown`, so an extraction running
  at exit is not cancelled.
- Progress is logged at debug only.

## TODO

- [ ] Dialect presets a project defines, for `:dialect-preset:`.
- [ ] A cache for parsed doc comments that keeps only the costly
  results, in place of the index carrying all of them.
