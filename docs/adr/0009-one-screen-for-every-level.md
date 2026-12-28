# ADR 0009: one screen for every level

Date: 2026-12-28. Status: accepted.

## Context

The project was walked through in four graphs: the map, the module, the folder and the imports. Each one
had its own shape, its own meaning for the arrows and its own place for who uses and what is used. The
owner found moving among them confusing.

It was worse the larger the project. On one with 186 modules and 13 thousand files, the map took some 12
screens of cards, and what mattered to the focus, who uses it and what it uses, was mostly out of sight.

Three proposals were made as a prototype with that project, and the owner chose this one.

## Decision

1. **One screen for every level**: the project, its areas, its modules, their folders and the files. It
   always looks the same and has the same keys. The path on top says where it is.
2. **An axis from left to right**: who uses the focus on the left, what is beside it in the middle, what
   it uses on the right. `←` and `→` go there. It replaces the drawing from top to bottom.
3. **Rows of text, not cards.** Three times as many fit, and a name is hardly ever cut. The contents of a
   file, where the shape of a type matters, keep their cards.
4. A project with more than 12 modules has **areas**, from the dots in the names of the modules or,
   without them, from their folders.
5. A link to something out of the open level goes to **the part that is beside the closest place that has
   both**: from a file, another file of its folder, but the module when it is in another one.
6. A link that is followed is **pinned**: down the levels, the parts that hold it say how many imports
   they have, and the focus goes to the one with the most.
7. `Esc` goes **out** one level, and `Backspace` undoes the last step. They used to be the same.
8. The levels and their links are facts about the project, so they are in `core::query::levels`.

## Consequences

- The zoom, the groups of alike boxes, the layers that share a row and the first card of a folder are
  gone: there is nothing left for them to solve.
- The three columns of a file are now the view of its imports (`g`), with every neighbor by name. `f` is
  gone.
- The layers are still there: what uses is above what is used, with a dotted line between two layers, and
  what has no link comes last.
- Far users are told by their part, not one by one. To see each file there is `g`.
- An area is made up by the program. When neither the names nor the folders say anything, there are none.
