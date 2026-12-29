# ADR 0004: languages are added by the user, as descriptions

Date: 2026-12-26. Status: accepted. [ADR 0008](0008-languages-say-what-the-review-looks-for.md) adds a table to the format.

## Context

The explorer must open a project in any language. The owner does not want it to be born with
languages that a developer may never use: a grammar of tree-sitter for each one adds megabytes and
build time to everybody.

An extension with a real grammar would be a compiled library. Loading one needs `unsafe`, which the
workspace forbids, or a WebAssembly runtime, a dependency larger than the program. The user would
also need a compiler to make one.

## Decision

1. Rust, TypeScript and JavaScript stay built in, with their grammars.
2. Any other language is a **description**: a TOML file with extensions, comments, keywords and
   regular expressions for what is declared and imported ([format](../languages.md)). The user adds
   it to their settings folder with `tscope language add`.
3. Without a description, a file is read by what most languages have in common, so every project
   opens.
4. Descriptions **never come from the explored project**: one may name a server, which is a program
   to run.
5. The ready ones are in [`languages/`](../../languages), outside the program.

## Consequences

- One new direct dependency, `regex`. It was already in the build, under `ignore`.
- A description is approximate: it does not know the grammar, only the shape of the text. Generated
  names and unusual formatting escape it.
- Without a server, symbols come from the text too, and their links are lines with the same name.
  The screen says `≈ Named at` and not `Used at`.
- If a language needs more precision than this, a grammar for it reopens the decision.

![A Python project, with the language added](../assets/screens/python-map.png)
