//! The review of the changes of a branch, on a repository made for it.
// The helpers are only used by tests.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use telescope_rs_core::model::{Diff, Languages, Project};
use telescope_rs_core::scan;
use telescope_rs_core::scan::diff::{self, DiffError};

/// Six lines of code, which are also in the file that copies them.
const BLOCK: &str = "    let mut total = 0;
    for value in values {
        total += value * 3;
    }
    total += values.len();
    let average = total / 2;
    average + total
";

fn git(root: &Path, arguments: &[&str]) {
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
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn paths(project: &Project, files: &[telescope_rs_core::model::FileId]) -> Vec<PathBuf> {
    let files = files.iter();
    files
        .map(|file| project.files[file.0 as usize].path.clone())
        .collect()
}

fn scan(root: &Path) -> Project {
    scan::scan(root, 90, &Languages::default(), |_| {}).unwrap()
}

#[test]
fn what_a_branch_does_to_the_structure_is_told() {
    let root = std::env::temp_dir().join(format!("trs-review-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let summed = format!("pub fn sum(values: &[usize]) -> usize {{\n{BLOCK}}}\n");
    write(
        &root,
        "Cargo.toml",
        "[package]\nname = \"shop\"\n\n[dependencies]\nserde = \"1\"\n",
    );
    write(&root, "src/lib.rs", "mod cart;\nmod money;\nmod old;\n");
    write(&root, "src/money.rs", &summed);
    write(
        &root,
        "src/cart.rs",
        "use crate::money::sum;\npub fn total() {}\n",
    );
    write(
        &root,
        "src/old.rs",
        "use crate::money::sum;\npub fn gone() {}\n",
    );
    git(&root, &["init", "-q"]);
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "base"]);
    git(&root, &["switch", "-qc", "work"]);

    // Committed: `money` now needs `cart`, which needs it.
    let money = format!("use crate::cart::total;\nuse serde::Serialize;\n{summed}");
    write(&root, "src/money.rs", &money);
    fs::remove_file(root.join("src/old.rs")).unwrap();
    write(&root, "src/lib.rs", "mod cart;\nmod money;\nmod report;\n");
    git(&root, &["add", "-A", "src/money.rs", "src/old.rs"]);
    git(&root, &["commit", "-qm", "cycle"]);
    // Not committed, and one of them git does not know.
    let report =
        format!("use crate::cart::total;\npub fn print(values: &[usize]) -> usize {{\n{BLOCK}}}\n");
    write(&root, "src/report.rs", &report);

    let project = scan(&root);
    let found: Diff = diff::since(&project, "main").unwrap();
    let review = &found.review;
    assert_eq!(
        paths(&project, &found.files),
        ["src/lib.rs", "src/money.rs", "src/report.rs"].map(PathBuf::from)
    );
    assert_eq!(found.others, [PathBuf::from("src/old.rs")]);
    assert_eq!(
        paths(&project, &review.uncommitted),
        ["src/lib.rs", "src/report.rs"].map(PathBuf::from)
    );
    let added: Vec<_> = review
        .added_imports
        .iter()
        .map(|&(from, to)| paths(&project, &[from, to]))
        .collect();
    assert_eq!(
        added,
        [
            ["src/money.rs", "src/cart.rs"].map(PathBuf::from),
            ["src/report.rs", "src/cart.rs"].map(PathBuf::from),
        ]
    );
    assert_eq!(
        review.removed_imports,
        [(PathBuf::from("src/old.rs"), PathBuf::from("src/money.rs"))]
    );
    assert_eq!(review.new_cycles.len(), 1);
    assert_eq!(
        paths(&project, &review.new_cycles[0]),
        ["src/cart.rs", "src/money.rs"].map(PathBuf::from)
    );
    let libraries: Vec<_> = review.new_libraries.iter().map(|it| &*it.1).collect();
    assert_eq!(libraries, ["serde"]);
    assert!(paths(&project, &review.untested).contains(&PathBuf::from("src/report.rs")));
    let [copy] = &review.duplicates[..] else {
        panic!("{:?}", review.duplicates);
    };
    assert_eq!(
        paths(&project, &[copy.file, copy.other]),
        ["src/report.rs", "src/money.rs"].map(PathBuf::from)
    );
    assert_eq!(copy.function.as_deref(), Some("print"));
    assert_eq!(review.steps.len(), 3);
    // Comparing writes nothing.
    assert!(matches!(
        diff::since(&project, "nothing"),
        Err(DiffError::Git { .. })
    ));
    let status = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&status.stdout),
        " M src/lib.rs\n?? src/report.rs\n"
    );
    fs::remove_dir_all(&root).unwrap();
}
