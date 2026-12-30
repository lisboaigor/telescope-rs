# Languages

Rust, TypeScript and JavaScript are built in. Every other language is read by what most of them have
in common, until the user adds a description of it. Why: [ADR 0004](adr/0004-languages-as-extensions.md).

| Command                                           | What it does                                    |
| ------------------------------------------------- | ----------------------------------------------- |
| `tscope language list`                  | Shows the languages and the folder they are in  |
| `tscope language add languages/go.toml` | Adds a language, or replaces it                 |
| `tscope language remove go`             | Removes it, by the name of its file             |

A path that is not in the current folder is looked for where the program was installed, so
`languages/go.toml` works from any folder and on every system, if the package brought the
[ready ones](../languages). `cargo install` brings only the program: download the file, and give its
path.

They are kept in `~/.config/tscope/languages`, or below `$XDG_CONFIG_HOME`; on Windows, in
`%APPDATA%\tscope\languages`. An open
explorer needs to be opened again. One that is not valid is reported and left out. If two want the
same extension, the first file name wins; the built-in languages cannot be replaced.

Ready in [`languages/`](../languages): C and C++, C#, Go, Java, Kotlin, PHP, Python, Ruby and Swift.

A Python project, after `tscope language add languages/python.toml`:

![The module map of a Python project](assets/screens/python-map.png)

![What is in one of its folders](assets/screens/python.png)

## Format

A TOML file. Only `name` and `files` are required, and an unknown field is an error. Patterns are
[regular expressions of Rust](https://docs.rs/regex/latest/regex/#syntax), without looking ahead or
behind; `^` and `$` are about lines. Between single quotes, TOML leaves `\` alone.

```toml
name = "Lua"
files = ["lua"]                  # extensions, or whole names such as "Rakefile"
main = ["init.lua", "main.lua"]  # what stands for a folder, the most important first

[text]
line_comments = ["--"]
block_comments = [["--[[", "]]"]]
strings = ['"', "'"]
blocks = "indent"                # or "braces", if not said
keywords = ["function", "local", "return"]

[[declares]]
kind = "Function"
pattern = '^[ \t]*(?:local[ \t]+)?function[ \t]+(?<name>[\w.:]+)'
public = '^[ \t]*function'

[[imports]]
pattern = '''\brequire[ \t(]*["'](?<path>[\w.]+)["']'''
to = "module"
```

| Table           | Fields                                                                           |
| --------------- | -------------------------------------------------------------------------------- |
| `text`          | How comments, strings and blocks look. A string mark of three letters, or `` ` ``, goes through several lines |
| `[[declares]]`  | `kind` (`Module`, `Struct`, `Class`, `Enum`, `Interface`, `Impl`, `TypeAlias`, `Function`, `Method`, `Field`, `Constant`), `pattern` with the group `name`, and `public`, searched in what `pattern` found. The first rule that finds a name wins. A function inside of a type becomes a method, and what is inside of a function is left out |
| `[[imports]]`   | `pattern` with the group `path` and, if they come apart, `names`; `to`; `separator`, `.` if not said; `inside`, to search only in its group `body` |
| `library`       | The group `name` is the external library of an import that leads nowhere. What does not match, as the standard library, is not one |
| `package`       | How files see each other without naming a file: below                             |
| `[[manifests]]` | `file` (a name, or `*.csproj`) makes its folder a module. `name` and `summary` find both, in the groups `name` and `text` |
| `server`        | `command` and `language_id` of an LSP server. It must not write to the project   |
| `words`         | How the language calls a kind: `Interface = "protocol"`                          |

### Where an import leads

| `to`      | Leads to                                                                              |
| --------- | ------------------------------------------------------------------------------------- |
| `file`    | A path, from the folder of the file or, if nothing is there, the end of some path      |
| `module`  | Names of folders and files, looked for in the folders above and in their `src`. Separators at the start go up, as in Python |
| `package` | The files that declare the name, or the names used, of a package                      |
| `guess`   | Any file that looks like it. It never counts as unresolved nor as a library           |

### What the review looks for

The table `[review]` is optional. Without it, the review of a change only has the alerts that one
line tells. [C#](../languages/csharp.toml) is an example.

```toml
[review]
test = '''\bfunc\s+(?<name>Test\w+)\('''
check = '''\bt\.(?:Error|Fatal)f?\(|\b(?:assert|require)\.\w+\('''
dropped_error = '''\bif err != nil \{\s*\}'''
```

| Field            | Finds                                                                            |
| ---------------- | -------------------------------------------------------------------------------- |
| `test`           | A test, up to the `(` of its parameters, with what it is called in the group `name` |
| `check`          | Each check of a test. With fewer than before, it is told                         |
| `weak_check`     | Of the checks, the ones that say little, such as "is not null"                   |
| `dropped_error`  | An error that is caught and dropped. With a comment in it, or on the line before, it is a decision and is not told |
| `harmless_error` | Searched in what `dropped_error` found: errors that are fine to drop             |
| `unwritten`      | Code that only says that it is not written yet                                   |
| `loose_calls`    | `true` where a call with other arguments is not wrong, as in JavaScript          |

Comments are blank for these patterns, and so is what is inside of strings: only two `"` are left of
one, also of `'this'`. `^` and `$` are about lines, and a pattern may go through several.

### Packages

In Go, Java or C#, files use each other without an import that names a file. With `package`, a link
is a word of the code that some file of the package declares. A name in more than three files says
nothing, and is left out.

| Field         | Meaning                                                                    |
| ------------- | -------------------------------------------------------------------------- |
| `pattern`     | Finds the package in the text, in the group `name`                         |
| `path`        | Finds it in the path of the file                                           |
| `prefix`      | A manifest whose name comes before the folder in an import, as `go.mod`    |
| `family`      | Languages that share packages, as Java and Kotlin                          |
| `sees_parents` | The packages around it need no import either, as in C#                    |
| `shares_all`  | Functions and constants count too, and not only types                      |

## Without a server

If the language has none, or it is not installed, the symbols of a file come from its text. Their
links are the lines with the same name in the file and in those that import it, under
`≈ Named at`: two things with the same name are not told apart.
