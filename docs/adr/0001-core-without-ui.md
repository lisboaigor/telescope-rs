# ADR 0001: the core does not know the UI

Date: 2026-12-26. Status: accepted. Requested by the project owner.

## Context

The primary UI is the TUI, but others may appear on top of the same base.

## Decision

1. Workspace with `core`, `editor` and `tui`. Dependencies point to `core`.
2. `core` returns serializable and complete data. It does not cut lists, does not
   format text and does not know the screen size.
3. The conversation goes through `Explorer` (requests) and `Event` (answers), which
   work both in the same process and as JSON.
4. Focus and history live in each UI: another one may navigate differently.

## Consequences

- The compiler prevents `core` from using the TUI; a test prevents UI libraries
  from entering its `Cargo.toml`.
- `examples/dump.rs` is a minimal second UI, which keeps the separation honest.
- Similar navigation rules may repeat across UIs. Moving them is only worth it when
  the second one exists.
