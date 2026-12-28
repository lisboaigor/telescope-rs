# ADR 0008: C# is built in, with a grammar

Date: 2026-12-28. Status: accepted. Changes points 1 and 5 of [ADR 0004](0004-languages-as-extensions.md).

## Context

The review compares tests, handlers and calls. That needs to know where a method starts and ends and
what is a call, which a description by patterns does not tell. ADR 0004 left the door open: "if a
language needs more precision than this, a grammar for it reopens the decision".

The owner has a C# project of 14 thousand files to use the program on every day, which makes it the
one language, besides the ones built in, where it can be made to work well and be checked.

## Decision

1. C# is built in: `tree-sitter-c-sharp`, a new dependency, reads what a file declares and what the
   review looks at.
2. Its namespaces, manifests and server stay described in `languages/csharp.toml`, now part of the
   program: linking files by namespace works by patterns, and is much faster on a large project.
3. A C# description that the user added before is not used any more, as for the other languages that
   are built in.
4. No other language gets a grammar until C# passes [the measure](../measuring.md).

## Consequences

- The program grows by the size of the grammar, for everybody.
- The clues that need a grammar only exist in Rust, TypeScript, JavaScript and C#. In the other
  languages the review keeps the ones that a line alone tells.
