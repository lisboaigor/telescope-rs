//! What the review says about a change, on a repository made for it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tscope_core::model::{ApiKind, Languages, SignalKind, Skip};
use tscope_core::scan;
use tscope_core::trend;

fn run(root: &Path, arguments: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=Ana", "-c", "user.email=ana@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(arguments)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(done.status.success(), "{arguments:?}: {done:?}");
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A repository with one commit in `main` and a branch with a change committed by two hands.
fn repository(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    run(&root, &["init", "-q", "-b", "main"]);
    write(&root, "tscope.toml", "sensitive = [\"carrinho\"]\n");
    write(
        &root,
        "src/total.ts",
        "export function total(a: number) {\n  return a;\n}\n",
    );
    write(
        &root,
        "src/carrinho.ts",
        "import { total } from './total';\nexport const sum = total(1);\n",
    );
    write(&root, "src/layout.ts", "export const one = [1, 2];\n");
    write(&root, "src/old.ts", "export const moved = 'as it was';\n");
    write(
        &root,
        "src/total.test.ts",
        "it('sums', () => {\n  expect(total(1)).toBe(1);\n});\n",
    );
    run(&root, &["add", "."]);
    run(&root, &["commit", "-q", "-m", "Start"]);
    run(&root, &["switch", "-q", "-c", "work"]);
    write(
        &root,
        "src/total.ts",
        "export function total(a: number, b: number) {\n  // @ts-ignore\n  return a + b;\n}\n",
    );
    write(&root, "src/layout.ts", "export const one = [\n  1, 2\n];\n");
    fs::remove_file(root.join("src/old.ts")).unwrap();
    write(
        &root,
        "src/new/place.ts",
        "export const moved = 'as it was';\n",
    );
    write(&root, "src/total.test.ts", "it.skip('sums', () => {});\n");
    write(&root, "lcov.info", "SF:src/total.ts\nDA:2,1\nDA:3,0\n");
    run(&root, &["add", "src", "tscope.toml"]);
    run(
        &root,
        &[
            "commit",
            "-q",
            "-m",
            "Sum two\n\nCo-Authored-By: Claude <noreply@anthropic.com>",
        ],
    );
    root
}

#[test]
fn the_review_says_what_to_look_at() {
    let root = repository("review-reading");
    let project = scan::scan(&root, 0, &Languages::default(), |_| {}).unwrap();
    let diff = scan::diff::since(&project, "main").unwrap();
    let review = diff.review;

    let signals: Vec<_> = review.signals.iter().map(|signal| signal.kind).collect();
    for kind in [
        SignalKind::TestSkipped,
        SignalKind::FewerChecks,
        SignalKind::CheckSilenced,
    ] {
        assert!(signals.contains(&kind), "{signals:?}");
    }
    let skipped = |path: &str| {
        let mut skipped = review.skipped.iter();
        skipped
            .find(|(other, _)| other == Path::new(path))
            .map(|(_, why)| *why)
    };
    assert_eq!(skipped("src/layout.ts"), Some(Skip::Formatting));
    assert_eq!(skipped("src/new/place.ts"), Some(Skip::Moved));
    // It is told once, where it is now.
    assert_eq!(skipped("src/old.ts"), None);
    assert!(!diff.others.contains(&"src/old.ts".into()));
    assert_eq!(skipped("src/total.ts"), None);

    let total = review.api.iter().find(|change| change.name == "total");
    let total = total.unwrap();
    assert_eq!(total.kind, ApiKind::Signature);
    assert!(total.users.contains(&PathBuf::from("src/carrinho.ts")));

    let coverage = review.coverage.unwrap();
    assert_eq!(coverage.missed, [(PathBuf::from("src/total.ts"), vec![3])]);
    assert_eq!((review.assisted.commits, review.assisted.assisted), (1, 1));
    assert_eq!(review.assisted.names, ["Claude"]);
    assert!(review.parts.contains_key(Path::new("src/total.ts")));
}

#[test]
fn the_trend_reads_old_versions_without_touching_the_project() {
    let root = repository("review-trend");
    let cache = root.with_extension("cache");
    let weeks = trend::weeks(&root, 3, &Languages::default(), &cache).unwrap();
    // Everything was committed now: the weeks before have no commit.
    let now = weeks.last().unwrap();
    assert_eq!((now.ago, now.files), (0, 5));
    assert!(now.lines > 0);
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
}
