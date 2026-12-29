# ADR 0008: a language says what the review looks for in it

Date: 2026-12-28. Status: accepted. Adds to [ADR 0004](0004-languages-as-extensions.md).

## Context

The review compares tests, errors that are dropped and calls. For that it needs to know what a test
is in each language. C# has to work very well, since the owner uses the program on a C# project of
17 thousand files every day.

Building C# in, with a grammar, was considered and refused by the owner: languages stay extensions,
and nobody should carry one they do not use.

## Decision

1. A description may have a table `[review]`: patterns for a test, a check, a weak check, an error
   that is dropped, one that is harmless and code that is not written yet
   ([format](../languages.md#what-the-review-looks-for)).
2. The built-in languages use the same fields, in `crates/core/src/languages/review.toml`, so that
   there is one way of finding things and not two.
3. The patterns run on text whose strings and comments are blank. Where a test ends is found by its
   brackets, and what a call takes by its commas. Neither needs a grammar.
4. C# is the only extension with `[review]` until it passes [the measure](../measuring.md).

## Consequences

- No new dependency, and any language can have the same alerts by adding some lines.
- Who added C# before has to add it again: `tscope language add languages/csharp.toml`. Version
  0.1.0 does not know the table and refuses the new file.
- It stays approximate. A brace in unusual code may end a test too early, and types are not compared.
