//! Questions to git, over real repositories.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use telescope_rs_core::git::{self, Entry, Filter, Page, PatchKind, RefKind, Search};
use telescope_rs_core::model::Languages;

/// Runs git without the settings of whoever runs the tests.
fn run(root: &Path, author: &str, arguments: &[&str]) {
    let output = Command::new("git")
        .args(["-c", &format!("user.name={author}")])
        .args(["-c", "user.email=test@example.com"])
        .args(arguments)
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{arguments:?}: {output:?}");
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// `main` with three commits by two people, a rename and a tag, and `work` with one more. The
/// branch in use is `main`. `name` must be unique.
fn repository(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    write(&root, "src/old name.rs", "one\ntwo\nthree\nfour\n");
    write(&root, "other.txt", "other\n");
    run(&root, "Ana", &["init", "-q", "-b", "main"]);
    run(&root, "Ana", &["add", "."]);
    run(&root, "Ana", &["commit", "-q", "-m", "Create [all]"]);
    run(&root, "Juliana", &["mv", "src/old name.rs", "src/new.rs"]);
    run(&root, "Juliana", &["commit", "-q", "-m", "Rename"]);
    write(&root, "src/new.rs", "one\ntwo\nTHREE\nfour\nfive\n");
    run(&root, "Ana", &["commit", "-q", "-a", "-m", "Shout"]);
    run(&root, "Ana", &["tag", "-a", "v1", "-m", "First version"]);
    run(&root, "Bia", &["checkout", "-q", "-b", "work"]);
    write(&root, "other.txt", "needle*\n");
    run(&root, "Bia", &["commit", "-q", "-a", "-m", "Work"]);
    run(&root, "Bia", &["checkout", "-q", "main"]);
    root
}

fn subjects(entries: &[Entry]) -> Vec<&str> {
    let entries = entries.iter();
    entries.map(|entry| entry.commit.subject.as_str()).collect()
}

fn list(root: &Path, filter: &Filter) -> Vec<Entry> {
    git::commits(root, filter, 50).unwrap()
}

#[test]
fn commits_are_listed_by_file_person_lines_and_branch() {
    let root = repository("git-lists");
    let file = Filter {
        path: "src/new.rs".into(),
        ..Filter::default()
    };
    let all = list(&root, &file);
    assert_eq!(subjects(&all), ["Shout", "Rename", "Create [all]"]);
    assert_eq!((all[0].added, all[0].removed), (2, 1));
    // Before the rename it had another name.
    assert_eq!(all[2].path.as_deref(), Some(Path::new("src/old name.rs")));

    let by = |name: &str| Filter {
        author: Some(name.into()),
        ..Filter::default()
    };
    // `Ana` is also in `Juliana`.
    assert_eq!(
        subjects(&list(&root, &by("Ana"))),
        ["Shout", "Create [all]"]
    );
    assert_eq!(subjects(&list(&root, &by("Juliana"))), ["Rename"]);

    let lines = |from, to| Filter {
        lines: Some((from, to)),
        ..file.clone()
    };
    assert_eq!(subjects(&list(&root, &lines(3, 3)))[0], "Shout");
    assert!(!subjects(&list(&root, &lines(1, 1))).contains(&"Shout"));

    let on = |name: &str| Filter {
        reference: Some(name.into()),
        ..Filter::default()
    };
    assert_eq!(subjects(&list(&root, &on("work")))[0], "Work");
    assert!(git::commits(&root, &on("--output=stolen"), 5).is_err());
    assert!(!root.join("stolen").exists());

    let people = git::contributors(&root, Path::new("")).unwrap();
    let people: Vec<_> = people
        .iter()
        .map(|person| (person.name.as_str(), person.commits))
        .collect();
    assert_eq!(people, [("Ana", 2), ("Juliana", 1)]);
}

#[test]
fn searches_look_in_every_branch() {
    let root = repository("git-searches");
    let search = |text: &str| {
        let filter = Filter {
            search: Search::parse(text),
            ..Filter::default()
        };
        let entries = list(&root, &filter);
        let subjects = subjects(&entries).into_iter();
        subjects.map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(search("WORK"), ["Work"]);
    // Texts are not patterns.
    assert_eq!(search("[all]"), ["Create [all]"]);
    assert_eq!(search("w.rk"), [""; 0]);
    assert_eq!(search("@juli"), ["Rename"]);
    assert_eq!(search("~needle*"), ["Work"]);
    assert_eq!(search("?OTHER"), ["Work", "Create [all]"]);
    let hash = &list(&root, &Filter::default())[1].commit.hash;
    assert_eq!(search(&format!("#{}", &hash[..8])), ["Rename"]);
}

#[test]
fn branches_tags_stashes_and_worktrees_are_listed() {
    let root = repository("git-refs");
    let branches = git::references(&root, RefKind::Branch).unwrap();
    let current: Vec<_> = branches.iter().filter(|branch| branch.is_current).collect();
    assert_eq!((branches.len(), current[0].name.as_str()), (2, "main"));
    let tags = git::references(&root, RefKind::Tag).unwrap();
    let head = &list(&root, &Filter::default())[0].commit.hash;
    assert_eq!((tags[0].name.as_str(), &tags[0].commit.hash), ("v1", head));
    assert_eq!(git::references(&root, RefKind::Remote).unwrap(), []);

    assert_eq!(git::stashes(&root).unwrap(), []);
    write(&root, "other.txt", "aside\n");
    run(&root, "Ana", &["stash", "push", "-q", "-m", "Later"]);
    let stashes = git::stashes(&root).unwrap();
    assert_eq!(stashes[0].0, "stash@{0}");
    assert!(stashes[0].1.subject.contains("Later"));
    let patch = git::show(&root, &stashes[0].1.hash).unwrap();
    assert!(patch.lines.iter().any(|line| line.text == "aside"));

    let trees = git::worktrees(&root).unwrap();
    assert_eq!(trees[0].branch.as_deref(), Some("main"));

    let graph = git::graph(&root, 50).unwrap();
    let refs: Vec<_> = graph.iter().flat_map(|row| &row.refs).collect();
    assert!(
        refs.contains(&&"HEAD -> refs/heads/main".to_owned()),
        "{refs:?}"
    );
    assert_eq!(graph.len(), 4);
    assert!(graph.iter().any(|row| row.parents.is_empty()), "{graph:?}");
}

#[test]
fn branches_and_revisions_are_compared() {
    let root = repository("git-compare");
    let same = git::compare(&root, "work", 50).unwrap();
    assert_eq!((same.here.len(), subjects(&same.there)), (0, vec!["Work"]));
    run(&root, "Bia", &["checkout", "-q", "work"]);
    let other = git::compare(&root, "main", 50).unwrap();
    assert_eq!(
        (subjects(&other.here), other.there.len()),
        (vec!["Work"], 0)
    );
    assert_eq!(
        other.patch.files().collect::<Vec<_>>(),
        [Path::new("other.txt")]
    );

    let filter = Filter {
        path: "src/new.rs".into(),
        ..Filter::default()
    };
    let first = list(&root, &filter).pop().unwrap();
    let path = first.path.unwrap();
    let source = git::file_at(&root, &Languages::default(), &first.commit.hash, &path).unwrap();
    assert_eq!(source.lines[2], "three");
    let blame = git::blame(&root, &path, Some(&first.commit.hash)).unwrap();
    assert_eq!((blame.commits.len(), blame.lines.len()), (1, 4));
}

#[test]
fn what_is_not_committed_is_seen_without_running_anything() {
    let root = repository("git-disk");
    write(&root, "src/new.rs", "zero\none\ntwo\nTHREE\nfive\n");
    write(&root, "unknown.txt", "");
    // A repository that would run a program to read its files.
    write(&root, ".gitattributes", "*.rs filter=evil diff=evil\n");
    let evil = "touch stolen; cat";
    for key in [
        "filter.evil.clean",
        "filter.evil.smudge",
        "diff.evil.textconv",
        "diff.external",
    ] {
        run(&root, "Ana", &["config", key, evil]);
    }
    run(&root, "Ana", &["config", "filter.evil.required", "true"]);
    run(&root, "Ana", &["config", "core.fsmonitor", "touch stolen"]);
    let index = fs::read(root.join(".git/index")).unwrap();

    let hunks = git::hunks(&root, Path::new("src/new.rs")).unwrap();
    assert_eq!((hunks[0].before, hunks[0].after), ((0, 0), (1, 1)));
    assert_eq!(git::committed_line(&hunks, 4), Some(3));
    let patch = git::changes(&root).unwrap();
    let files: Vec<_> = patch.files().collect();
    assert!(files.contains(&"unknown.txt".into()), "{files:?}");
    let added = patch
        .lines
        .iter()
        .filter(|line| line.kind == PatchKind::Added);
    assert!(added.clone().any(|line| line.text == "zero"));
    let blame = git::blame(&root, Path::new("src/new.rs"), None).unwrap();
    assert_eq!(blame.lines[0], None);
    git::commits(&root, &Filter::default(), 5).unwrap();

    assert!(!root.join("stolen").exists());
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
}

#[test]
fn a_file_with_only_another_date_did_not_change() {
    let root = repository("git-dates");
    write(&root, "other.txt", "changed\n");
    let same = root.join("src/new.rs");
    let file = fs::File::options().write(true).open(same).unwrap();
    let long_ago = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    file.set_modified(long_ago).unwrap();
    let index = fs::read(root.join(".git/index")).unwrap();

    let since = git::since(&root, "main").unwrap();
    let other = [PathBuf::from("other.txt")].into();
    assert_eq!(since.modified, other);
    assert_eq!(since.uncommitted, other);
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
}

#[test]
fn links_lead_to_the_site() {
    let root = repository("git-links");
    let page = Page::File("src/new.rs".into(), Some("abc".into()), Some(3));
    let error = git::link(&root, &page).unwrap_err();
    assert_eq!(error.to_string(), "git: the repository has no remote");
    let address = "https://me:secret@github.com/a/b.git";
    run(&root, "Ana", &["remote", "add", "origin", address]);
    let link = |root: &Path, page: &Page| git::link(root, page).unwrap();
    assert_eq!(
        link(&root, &page),
        "https://github.com/a/b/blob/abc/src/new.rs#L3"
    );
    // The project may be a folder of the repository.
    let page = Page::File("new.rs".into(), Some("abc".into()), None);
    assert_eq!(
        link(&root.join("src"), &page),
        "https://github.com/a/b/blob/abc/src/new.rs"
    );
    assert_eq!(
        link(&root, &Page::Commit("abc".into())),
        "https://github.com/a/b/commit/abc"
    );
}
