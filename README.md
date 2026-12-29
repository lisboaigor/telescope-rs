<div align="center">
  <img src="docs/assets/logo.svg" width="140" height="140" alt="">
</div>

<h1 align="center">telescope-rs</h1>

<h4 align="center">
  <a href="#️-installation">Install</a>
  ·
  <a href="#-first-steps">First steps</a>
  ·
  <a href="docs/languages.md">Languages</a>
  ·
  <a href="docs/integrations.md">Integrations</a>
  ·
  <a href="docs/screens.md">Screens and keys</a>
</h4>

<p align="center">
  <img src="https://img.shields.io/badge/license-MIT%20or%20Apache%202.0-cba6f7?style=for-the-badge&labelColor=302D41" alt="MIT or Apache 2.0">
  <img src="https://img.shields.io/badge/Rust-2024-fab387?style=for-the-badge&logo=rust&logoColor=D9E0EE&labelColor=302D41" alt="Rust 2024">
  <img src="https://img.shields.io/badge/interface-terminal-8bd5ca?style=for-the-badge&logo=gnubash&logoColor=D9E0EE&labelColor=302D41" alt="Terminal interface">
  <img src="https://img.shields.io/badge/your%20code-read%20only-a6da95?style=for-the-badge&labelColor=302D41" alt="Your code is only read">
</p>

<h3 align="center">Know what to read with care before you approve it.</h3>

<p align="center">
  What may go wrong in a change, what to read first and what to skip, with the map of the project behind it.
</p>

## 🌟 Preview

![Exploring the modules, who uses them, the code and the review of a change](docs/assets/demo.gif)

![The modules, the code and the review of a change, each in a theme](docs/assets/overview.png)

## ✨ Features

**Review what changed**

- Opens on what you are working on, a branch or a pull request, and says in one screen what may go
  wrong, what to read first and what to skip
- Alerts with a reason: a test that is gone or checks less, an error that is dropped, a function
  copied from another one, calls left behind by a new signature
- The code beside the list, and what you already read stays read
- The same without a screen, for [the CI and for your assistant](docs/integrations.md#review-without-a-screen)
- Runs on your machine, without AI: [why it works this way](docs/reviewing-ai-code.md)

![The review of a pull request](docs/assets/screens/pr.png)

**Understand a project**

- One screen from the whole project down to a file, as a graph of cards with the links of the focus
- `f` changes to rows, with who uses it on the left and what it uses on the right, and the choice is kept
- Large projects open as a few areas, and a link you follow stays in sight on the way down
- Layers in order, with the cycles marked, and the contents and code of each file one key apart
- Where to start reading, what a change reaches and why there is a cycle
- Heat map of what changes most, and what changes together without an import
- Keys of Neovim in the code, symbols from a language server when there is one

![The files of a folder as a graph, with the lines of the one in focus](docs/assets/screens/module.png)

**Work with git**

- Commit graph, branches, tags, stashes, worktrees, history and authors
- Pull requests opened in a copy, so your branch stays as it is, and their GitHub Actions

![The commit graph](docs/assets/screens/git.png)

**Make it yours**

- Rust, TypeScript and JavaScript built in, and [any other language you add](docs/languages.md). C# has
  all the alerts too: `tscope language add languages/csharp.toml`
- More than two hundred themes and your own, windows that move, and the mouse
- Rules about who may import whom, [checked in the CI](docs/integrations.md#rules)
- Neovim and VS Code open what you find

![Choosing a theme](docs/assets/screens/themes.png)

## ⚡ Requirements

- Linux, macOS or Windows
- To build it: [Rust](https://rustup.rs) 1.88 or newer, and a C compiler for the grammars
- [Git](https://git-scm.com)
- A terminal with true color (with 256 colors the closest ones are used)
- Optional:
  - [GitHub CLI](https://cli.github.com) (`gh`), for pull requests and Actions
  - `rust-analyzer` and `typescript-language-server`, for precise symbols
  - [Neovim](https://neovim.io) or [VS Code](https://code.visualstudio.com), to open what you find

## 🛠️ Installation

The program is called `tscope`. Choose one way:

| System                  | The quickest way                                              |
| ----------------------- | ------------------------------------------------------------- |
| macOS, Linux            | [Homebrew](#homebrew)                                         |
| Windows                 | [The ready package](#windows)                                 |
| Any, with Rust          | [Cargo](#cargo), from [crates.io](https://crates.io/crates/telescope-rs-tui) |
| Debian, Ubuntu, Fedora  | [The `.deb` or `.rpm`](#debian-ubuntu-and-fedora)             |
| Other Linux             | [The ready package](#package-for-linux-and-macos)             |

### Homebrew

```shell
brew install lisboaigor/tap/telescope-rs
```

### Cargo

On Linux, macOS and Windows. It builds the program on your machine, so it needs
[Rust](https://rustup.rs) and a C compiler:

```shell
cargo install telescope-rs-tui --locked
```

With [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall), the ready program is
downloaded instead, when the release has one for your system:

```shell
cargo binstall telescope-rs-tui
```

### Debian, Ubuntu and Fedora

Download the file of your processor from the
[latest release](https://github.com/lisboaigor/telescope-rs/releases/latest), and install it:

```shell
sudo apt install ./telescope-rs_*.deb      # Debian and Ubuntu
sudo dnf install ./telescope-rs-*.rpm      # Fedora
```

They do not update by themselves. The languages to add are in `/usr/share/telescope-rs/languages`.

### Windows

Run the `setup.exe` of the [latest release](https://github.com/lisboaigor/telescope-rs/releases/latest):
it installs for your user, without an administrator, and puts `tscope` in the `PATH`. It is not
signed, so Windows asks before running it.

Without an installer, download the `.zip` of the [latest release](https://github.com/lisboaigor/telescope-rs/releases/latest).
Then, in PowerShell, in the folder where it is:

```powershell
Expand-Archive telescope-rs-v*-windows-msvc.zip .
Copy-Item telescope-rs-v*-windows-msvc\tscope.exe "$env:LOCALAPPDATA\Microsoft\WindowsApps"
tscope C:\path\to\project
```

That folder is already in the `PATH` of Windows 10 and 11. Any other one of your `PATH` also works.

- The program is not signed. If Windows blocks it, allow it with
  `Unblock-File "$env:LOCALAPPDATA\Microsoft\WindowsApps\tscope.exe"`.
- Use [Windows Terminal](https://aka.ms/terminal), which has true color, and install
  [Git for Windows](https://git-scm.com/download/win).
- To build it with Cargo, the C compiler is the one of the
  [Build Tools of Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/), with
  "Desktop development with C++".
- The settings are in `%APPDATA%\telescope-rs`.
- A Neovim that is already open is not found there yet.

### Package for Linux and macOS

Download the one of your system, x86_64 or ARM, from the
[latest release](https://github.com/lisboaigor/telescope-rs/releases/latest), and put the program in a
folder of your `PATH`:

```shell
tar -xzf telescope-rs-v*.tar.gz
mkdir -p ~/.local/bin
install telescope-rs-v*/tscope ~/.local/bin/
tscope ~/path/to/project
```

On macOS, a package downloaded with the browser is not signed: allow the program with
`xattr -d com.apple.quarantine ~/.local/bin/tscope`.

### From a copy of the repository

To try it from a copy of the repository, without installing:

```shell
cargo run --release -- ~/path/to/project
```

The explored project is only read, never changed. The one exception is what you confirm on a pull
request at GitHub.

## 📦 First steps

| Key     | What it does                              |
| ------- | ----------------------------------------- |
| Arrows  | Walk among the cards of the open level    |
| `enter` | Goes in                                   |
| `esc`   | Goes out, and `backspace` undoes          |
| `f`     | Graph or rows, where links are followed   |
| `/`     | Searches modules, folders and files       |
| `i`     | Says where to start reading               |
| `v`     | Reads the code                            |
| `d`     | Reviews what changed                      |
| `G`     | Git: history, branches, pull requests     |
| `T`     | Themes                                    |
| `?`     | Every key                                 |
| `:q`    | Quits                                     |

### Review a change

In a folder with changes, `tscope` opens on their review. `esc` goes to the map and `d` comes back. To
compare with something else, give the folder first:

```shell
tscope . --diff          # what is not committed
tscope . --diff main     # the branch and what is not committed
tscope . --pr            # the pull request of the current branch
```

Any open pull request is in the `PRs` tab of the git dialog (`G`).

### Commands

| Command                                  | What it does                                              |
| ---------------------------------------- | --------------------------------------------------------- |
| `tscope <folder>`                        | Opens the project. Without a folder, the current one      |
| `tscope --churn-days 30 <folder>`        | Period of the heat map, 90 days if not said               |
| `tscope --theme nord <folder>`           | Opens with another [theme](docs/integrations.md#themes)   |
| `tscope --export mermaid <folder>`       | Prints the diagram of the modules                         |
| `tscope --export json <folder>`          | Prints all that is known; with `--diff`, also the changes |
| `tscope language add <file>`             | Adds a language; the ready ones are in [`languages/`](languages) |
| `tscope review <folder>`                 | Says what to look at in a change, without a screen: `--format markdown` for a comment, `--fail-on serious` for the CI |
| `tscope check <folder>`                  | Checks the rules about who may import whom                |
| `tscope check --base main <folder>`       | The same, failing only on what is new: for the CI        |
| `tscope trend <folder>`                  | Size, long and repeated code and cycles, week by week     |

## 🗒️ Documentation

| Document                                     | About                                  |
| -------------------------------------------- | -------------------------------------- |
| [Screens](docs/screens.md)                   | Each screen, its keys and limits       |
| [Integrations](docs/integrations.md)         | Imports, LSP, editors, git and rules   |
| [Languages](docs/languages.md)               | How to add one                         |
| [Architecture](docs/architecture.md)         | How it is built                        |
| [Measuring](docs/measuring.md)               | How often its alerts are right         |
| [Decisions](docs/adr)                        | Why it is this way                     |

## 🚀 Contributing

The code has three crates:

| Crate           | Role                                                        |
| --------------- | ----------------------------------------------------------- |
| `crates/core`   | Understands the project. Knows no UI                        |
| `crates/editor` | Talks to Neovim and VS Code                                 |
| `crates/tui`    | Terminal UI, the first one. Builds the `tscope` program |

Read [`CLAUDE.md`](CLAUDE.md) for the rules of the code, then check your change:

```shell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## ⭐ Credits

- [Ratatui](https://ratatui.rs) and [tree-sitter](https://tree-sitter.github.io), on which it is built
- [Helix](https://helix-editor.com), where many of the themes come from
- [GitLens](https://www.gitkraken.com/gitlens), the reference for the git features

## 📄 License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your choice. What you contribute is under
both, unless you say otherwise.

The themes that come from other projects keep their own licenses, written in each file, with the texts in
[`themes/licenses`](crates/tui/themes/licenses). The ones under the GNU GPL are not built into the
program and stay in [`themes-gpl`](themes-gpl/README.md).
