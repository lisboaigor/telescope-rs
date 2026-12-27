# ADR 0003: threads and channels, without async

Date: 2026-12-26. Status: accepted.

## Context

The work is reading files (CPU and disk) and talking to one or two processes.

## Decision

`std::thread` and `std::sync::mpsc`, without Tokio. Neovim is called through its
command line, not by RPC with `nvim-rs`, which would require a runtime.

## Consequences

- Fewer dependencies, and the core API suits any UI, with or without a runtime.
- Each call to Neovim opens a process. That is fine to open a file and ask for the
  cursor; if we ever need to receive events from it, this decision is reopened.
