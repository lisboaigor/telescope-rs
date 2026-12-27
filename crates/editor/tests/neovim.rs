//! A real Neovim, without a screen. Without it installed, there is nothing to test.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::json;
use telescope_rs_core::model::Location;
use telescope_rs_editor::{Editor, cursor, neovim, open};

/// Ends it, also when the test fails.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(socket: &Path, file: &Path) -> Option<Server> {
    let child = Command::new("nvim")
        .args(["--clean", "--headless", "--listen"])
        .arg(socket)
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let server = Server(child);
    for _ in 0..200 {
        if socket.exists() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    Some(server)
}

fn run(socket: &Path, expression: &str) -> String {
    let output = Command::new("nvim")
        .arg("--server")
        .arg(socket)
        .args(["--remote-expr", expression])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[test]
fn opens_a_file_and_tells_where_the_cursor_is() {
    // A socket has a short limit of length: not in the folder of the tests.
    let folder = std::env::temp_dir().join(format!("trs-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let folder: PathBuf = folder.canonicalize().unwrap();
    let first = folder.join("first.txt");
    // Spaces and quotes are only text.
    let second = folder.join("a file's ção.txt");
    fs::write(&first, "one\n").unwrap();
    fs::write(&second, "one\ntwo\nação = 1\n").unwrap();
    let socket = folder.join("s");
    let Some(server) = start(&socket, &first) else {
        eprintln!("nvim is not installed: nothing was tested");
        return;
    };
    let editor = Editor::Neovim {
        address: socket.clone(),
    };
    let place = |path: &Path, line, column| Location {
        path: path.to_owned(),
        line,
        column,
    };
    assert_eq!(cursor(&editor).unwrap(), Some(place(&first, 1, 1)));

    let target = place(&second, 3, 8);
    open(&editor, &target).unwrap();
    assert_eq!(cursor(&editor).unwrap(), Some(target.clone()));

    // The explorer runs in a terminal of this same Neovim: it stays on the screen.
    run(&socket, "execute('tabnew | terminal sleep 60')");
    open(&editor, &target).unwrap();
    assert_eq!(cursor(&editor).unwrap(), Some(target.clone()));
    run(&socket, "execute('tabonly | only | terminal sleep 60')");
    open(&editor, &target).unwrap();
    // In another tab, without taking room from the terminal.
    let windows = "json_encode(map(range(1, tabpagenr('$')), {_, t -> \
        map(tabpagebuflist(t), {_, b -> getbufvar(b, '&buftype')})}))";
    assert_eq!(run(&socket, windows), r#"[["terminal"], [""]]"#);
    assert_eq!(cursor(&editor).unwrap(), Some(target.clone()));
    // Back on the terminal, the file is still the one of the editor, and the same tab serves.
    run(&socket, "execute('tabfirst')");
    assert_eq!(cursor(&editor).unwrap(), Some(target.clone()));
    let other = place(&first, 1, 2);
    open(&editor, &other).unwrap();
    assert_eq!(run(&socket, windows), r#"[["terminal"], [""]]"#);
    assert_eq!(cursor(&editor).unwrap(), Some(other));

    drop(server);
    let error = open(&editor, &target).unwrap_err().to_string();
    assert!(error.starts_with("nvim failed: "), "{error}");
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn the_server_that_neovim_runs_is_asked() {
    let folder = std::env::temp_dir().join(format!("trs-lsp-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let folder: PathBuf = folder.canonicalize().unwrap();
    let shown = folder.join("shown.rs");
    let other = folder.join("other.rs");
    for path in [&shown, &other] {
        fs::write(path, "fn a() {}\n").unwrap();
    }
    let socket = folder.join("s");
    let Some(_server) = start(&socket, &shown) else {
        eprintln!("nvim is not installed: nothing was tested");
        return;
    };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/server.lua");
    // Before there is a server, there is none to ask.
    assert_eq!(neovim::server(&socket, &shown).unwrap(), None);
    run(&socket, &format!("execute('luafile {}')", script.display()));
    let ready = (0..100).any(|_| {
        thread::sleep(Duration::from_millis(20));
        neovim::server(&socket, &shown).unwrap().is_some()
    });
    assert!(ready);

    let encoding = neovim::server(&socket, &other).unwrap();
    assert_eq!(encoding.as_deref(), Some("utf-16"));
    // Not of this type, and not in this project.
    for path in [folder.join("a.txt"), PathBuf::from("/elsewhere/a.rs")] {
        assert_eq!(neovim::server(&socket, &path).unwrap(), None, "{path:?}");
    }

    let seen = || run(&socket, "luaeval('table.concat(_G.seen, \" \")')");
    run(&socket, "luaeval('(function() _G.seen = {} end)()')");
    for (path, expected) in [
        // One that the editor does not show is opened only for the question.
        (&other, "Open symbols Close"),
        (&shown, "symbols"),
    ] {
        let params = json!({ "textDocument": { "uri": format!("file://{}", path.display()) } });
        let method = "textDocument/documentSymbol";
        let answer = neovim::request(&socket, path, method, &params).unwrap();
        assert_eq!(answer[0]["name"], path.to_str().unwrap());
        assert_eq!(seen(), expected);
        run(&socket, "luaeval('(function() _G.seen = {} end)()')");
    }
    let error = neovim::request(&socket, &shown, "textDocument/references", &json!({}));
    let error = error.unwrap_err().to_string();
    assert!(error.contains("does not support"), "{error}");
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_neovim_on_the_project_is_found() {
    let base = std::env::temp_dir().join(format!("trs-find-{}", std::process::id()));
    let run_folder = base.join("run/nvim.someone/abc");
    let project = base.join("project");
    let other = base.join("other");
    for folder in [&run_folder, &project, &other] {
        fs::create_dir_all(folder).unwrap();
    }
    let base = base.canonicalize().unwrap();
    let run_folder = base.join("run/nvim.someone/abc");
    let project = base.join("project");
    let file = project.join("a.txt");
    fs::write(&file, "a\n").unwrap();
    fs::write(base.join("other/b.txt"), "b\n").unwrap();
    assert_eq!(neovim::find(&base.join("run"), &project), None);

    let elsewhere = run_folder.join("nvim.1.0");
    let Some(_elsewhere) = start(&elsewhere, &base.join("other/b.txt")) else {
        eprintln!("nvim is not installed: nothing was tested");
        return;
    };
    // One on another project is never taken.
    assert_eq!(neovim::find(&base.join("run"), &project), None);
    let here = run_folder.join("nvim.2.0");
    let _here = start(&here, &file).unwrap();
    let found = (0..100).any(|_| {
        thread::sleep(Duration::from_millis(20));
        neovim::find(&base.join("run"), &project) == Some(here.clone())
    });
    assert!(found);
    fs::remove_dir_all(&base).unwrap();
}
