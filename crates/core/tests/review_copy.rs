//! The copy in which a pull request is checked out, with a repository in the place of GitHub.
// The helpers are only used by tests.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::Command;

use telescope_rs_core::review::copy;

fn git(root: &Path, arguments: &[&str]) -> String {
    let done = Command::new("git")
        .args(["-c", "user.name=a", "-c", "user.email=a@b.c"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(arguments)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(done.status.success(), "{arguments:?}: {done:?}");
    String::from_utf8_lossy(&done.stdout).into_owned()
}

#[test]
fn a_pull_request_is_checked_out_without_touching_the_project() {
    let base = std::env::temp_dir().join(format!("trs-copy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (server, project, cache) = (base.join("server"), base.join("shop"), base.join("cache"));
    fs::create_dir_all(server.join("web")).unwrap();
    git(&server, &["init", "-q"]);
    fs::write(server.join("web/a.ts"), "old\n").unwrap();
    git(&server, &["add", "."]);
    git(&server, &["commit", "-qm", "base"]);
    git(&base, &["clone", "-q", "server", "shop"]);
    for (number, text) in [(1, "one\n"), (2, "two\n")] {
        git(&server, &["switch", "-qc", &format!("p{number}"), "main"]);
        fs::write(server.join("web/a.ts"), text).unwrap();
        git(&server, &["commit", "-qam", "change"]);
        let name = format!("refs/pull/{number}/head");
        git(&server, &["update-ref", &name, "HEAD"]);
    }
    fs::write(project.join("web/a.ts"), "mine, not committed\n").unwrap();
    let state = || git(&project, &["status", "--porcelain=v2", "--branch"]);
    let before = state();

    let mut copies = Vec::new();
    for (number, text) in [(1, "one\n"), (2, "two\n"), (1, "one\n")] {
        let found = copy::checkout(&project.join("web"), number, "main", &cache).unwrap();
        assert!(found.starts_with(&cache), "{found:?}");
        assert_eq!(fs::read_to_string(found.join("a.ts")).unwrap(), text);
        copies.push(found);
    }
    assert!(copies.iter().all(|copy| *copy == copies[0]));
    assert_eq!(state(), before);
    assert!(git(&project, &["for-each-ref", "refs/telescope"]).is_empty());
    fs::remove_dir_all(&base).unwrap();
}
