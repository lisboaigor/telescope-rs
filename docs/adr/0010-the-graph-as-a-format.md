# ADR 0010: the graph as a format, and the one the program starts with

Date: 2026-12-28. Status: accepted. Amends [ADR 0009](0009-one-screen-for-every-level.md).

## Context

The one screen for every level replaced, among others, the graph of a folder: cards on a canvas, in
layers, with lines from the focus. The owner asked for it back, as a choice beside the rows.

## Decision

1. `f` switches between the graph and the rows. The graph is how the program starts: the owner asked
   for it, on 2026-12-29, after seeing both.
2. Every level may be a graph, from the project to a folder.
3. It is another drawing of the same level: the same parts, layers, links, path, pin, heat and lit
   files. What it needs comes from `core::query::levels`, so the core did not change.
4. Whoever chooses the rows keeps them: `graph = false` in `config.toml`, beside the theme.

## Consequences

- On the graph there are no sides: the arrows walk among the cards, and a link is followed in the rows.
  Who uses the focus and what it uses out of the open level are told at the bottom and in the details.
- The zoom, the groups of alike boxes and the layers that share a row did not come back. A drawing
  taller than the stage scrolls.
