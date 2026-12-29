# ADR 0005: the language server of the editor is used, when it has one

Date: 2026-12-27. Status: accepted. Changes ADR 0002, where the explorer always runs its own.

## Context

With the editor open on the same project, there were two servers reading it. `rust-analyzer` alone
takes hundreds of megabytes. The owner asked for one.

## Decision

1. Connected to Neovim, the explorer asks the client that Neovim already has for the file, and
   starts no server. One that it had started for that language is ended.
2. When Neovim has no client for the file, the explorer runs its own, as before. It does not make
   Neovim start one: that would load buffers in the editor that nobody asked for.
3. The core does not know the editor. It has a trait, `lsp::host::Host`, that the UI implements
   with the `editor` crate. It is a trait, and not an enum, because the core cannot name who is on
   the other side.
4. Neovim is not held while its server works: the request is sent, and the answer is looked for
   every few milliseconds with `nvim --remote-expr`.
5. VS Code does not let another program reach its servers without an extension. With it, there are
   still two.

## Consequences

- The server is the one of the editor, with its settings. If they run `cargo check` or build
  scripts, that is the editor doing what it already did; the explorer still writes nothing.
- A file with changes not saved is answered about as it is in the editor, and the lines may not
  match the ones on disk, which the explorer shows.
- A file that the editor does not have open is opened in the server only while it answers.
- While the server of the editor is still reading the project, answers may come incomplete, and the
  explorer cannot tell.
- Neovim is asked before each question, which costs two short processes.

![Symbols from a language server](../assets/screens/contents.png)
