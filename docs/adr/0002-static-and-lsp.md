# ADR 0002: imports by static analysis, symbols by LSP

Date: 2026-12-26. Status: accepted; item 3 still needs the owner's confirmation.

## Context

LSP answers well about one file or one symbol, but has no request that returns the
folder tree or the whole import graph.

## Decision

1. Modules, files and imports come from disk, with tree-sitter. Added languages have no grammar
   ([ADR 0004](0004-languages-as-extensions.md)).
2. LSP comes in on demand, for symbols and relations of **one** item.
3. The explorer starts its own server, instead of using the editor's.

## Consequences

- The map opens fast and works without any server.
- Import resolution is approximate: macros and re-exports escape it.
- With the editor open, there are two servers and twice the memory. Using Neovim's
  is in the parking lot of the plan. The "LSP via Neovim" panel of the prototype
  shows that idea, which is not the one adopted.
