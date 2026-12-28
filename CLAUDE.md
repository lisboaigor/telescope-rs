# telescope-rs: guide for agents

A tool to explore a software project quickly, at the macro level. Read this whole
file before changing anything.

**The whole project is in English**: code, documentation, messages, tests and
commits.

**State on 2026-12-28: every iteration of [`docs/plan.md`](docs/plan.md) is written but 30, which
needs people to [measure](docs/measuring.md) it.** The plan says what still waits for the owner.

## Sources of truth

| What                                              | Where                                          |
| ------------------------------------------------- | ---------------------------------------------- |
| What to do now, and in which order                | [`docs/plan.md`](docs/plan.md)                 |
| What it is for and what the owner has decided     | [`docs/product.md`](docs/product.md)           |
| Crates, dependencies, threads, data flow          | [`docs/architecture.md`](docs/architecture.md) |
| Each screen, focus, keys and overflow cases       | [`docs/screens.md`](docs/screens.md)           |
| How to review code written by AI, with sources    | [`docs/reviewing-ai-code.md`](docs/reviewing-ai-code.md) |
| Imports, LSP, editors, git, rules and trail       | [`docs/integrations.md`](docs/integrations.md) |
| Languages that the user adds, and their format    | [`docs/languages.md`](docs/languages.md)       |
| How to find out if the alerts are right           | [`docs/measuring.md`](docs/measuring.md)       |
| Decisions and why                                 | [`docs/adr/`](docs/adr)                        |
| **Approved prototype**: screens as text and code  | [`docs/prototype/`](docs/prototype/README.md)  |
| Ideas **not approved**: do not build unasked      | [parking lot](docs/plan.md#parking-lot) |
| What each type and function must do               | Its doc comment                                |

The prototype is also [on claude.ai](https://claude.ai/artifact/8ZekrzYQovzgJxc8duXf2u),
but it is private: it only opens in the owner's account. The copy in
`docs/prototype/` has everything you need.

If two sources disagree: `docs/screens.md` beats the prototype, and an ADR beats
the other documents. If the doubt changes what the user sees, ask.

## Where to start

1. Read `docs/product.md`, `docs/architecture.md` and `docs/plan.md`.
2. Open the program on this repository (`cargo run -- .`) and compare it with
   `docs/screens.md`.
3. Run the commands below to confirm that the starting point is green.
4. Do the next iteration of the plan. Only that one.

## Non-negotiable rules

1. **The core does not know the UI** ([ADR 0001](docs/adr/0001-core-without-ui.md)).
   - `crates/core` does not depend on `ratatui`, `crossterm`, `clap`, the `tui`
     crate or `editor`. The test `crates/core/tests/decoupling.rs` checks it.
   - The core returns data, never formatted text, color, width or screen
     position. How many boxes fit and where the focus is are UI problems.
   - A computation another UI would also need lives in `core::query`, not in the
     TUI.
   - Everything that goes out in an `Event` is serializable.
2. **Idiomatic Rust, without imitating object orientation.**
   - Data is `struct` and `enum`; rules are `match` and free functions. Methods
     only for pure queries on the value itself or for a live resource
     (`Explorer`).
   - Whoever transforms takes by value and returns the new one (`app::update`).
   - Closed alternatives are an `enum` (`Editor`, `Relations`), not `dyn Trait`. A
     trait only with two real implementations that an `enum` does not solve.
   - No gratuitous getters, needless builders, "managers" or "services".
   - `module.rs` plus the `module/` folder, without `mod.rs`.
3. **Everything in English**: names, comments, doc comments, messages to the
   user, documents and commits.
4. **Errors with `thiserror` 2.** No handwritten `Display` and no `anyhow`.
5. **Lints:** `unsafe` forbidden; `unwrap` and `expect` denied outside tests;
   every public item has a doc comment.
6. **One bad file breaks nothing.** Invalid syntax, broken manifest, missing git
   or LSP down become a warning, and the rest goes on.
7. **Read only.** The program never writes to the explored project. Acting on a pull request at
  GitHub, confirmed by the user, is the one change it makes elsewhere (ADR 0006).
8. **No language in the code** besides the built-in ones: a new one is a file in `languages/`
   ([ADR 0004](docs/adr/0004-languages-as-extensions.md)).
9. **No new dependency** without a clear need; if one comes in, say so in the
   commit.
10. **No attribution in commits**: no `Co-Authored-By` or any other line that
   credits an AI.
11. **No new feature in what is [frozen](docs/product.md#frozen)**: themes, authors, trends, git and
   merging. Only fixes.
12. **An alert has to earn its place** ([ADR 0007](docs/adr/0007-the-review-comes-first.md)): it needs
   evidence and says why it matters. In doubt, it is not told.

The skeleton is a starting point, not a contract: if a signature gets in the way,
change it. If you change a decision, change the ADR or the document first.

## Commands

```bash
cargo fmt --all
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo test --workspace
```

```bash
cargo run -p telescope-rs-core --example dump -- <folder>
```

```bash
cargo run -- <folder>
```

```bash
cargo run -- review .
```

## Skeleton marks

- `todo!("iteration N")`: to be filled in iteration N.
- `#[ignore = "iteration N"]`: acceptance criterion. Remove the `ignore` when you
  get there; do not change what the test expects without explaining why.
- `SKELETON:` in a comment: something temporary, with when to remove it.

To find them all: `grep -rnE 'todo!|SKELETON|ignore = "iter' crates Cargo.toml`.
