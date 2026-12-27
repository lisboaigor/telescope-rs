//! What the program prints without opening the screen, run as the user would.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `name` must be unique: the tests run at the same time.
fn create(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    for (path, content) in [
        (
            "a/package.json",
            r#"{ "name": "a", "bin": { "a": "./cli/start.ts" } }"#,
        ),
        ("a/cli/start.ts", "import 'b';"),
        ("b/package.json", r#"{ "name": "b" }"#),
        ("b/index.ts", ""),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    root
}

/// Exit code, output and errors.
fn run(root: &Path, arguments: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_tscope"))
        .args(arguments)
        .current_dir(root)
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn check_fails_when_a_rule_is_broken() {
    let root = create("report-check");
    let check = |rules: &str| {
        fs::write(root.join("telescope-rs.toml"), rules).unwrap();
        run(&root, &["check"])
    };
    let (code, output, _) = check("[[forbid]]\nfrom = \"b\"\nto = [\"*\"]");
    assert_eq!(
        (code, output.as_str()),
        (0, "1 rule checked · 0 forbidden imports\n")
    );

    let (code, output, _) = check("[[forbid]]\nfrom = \"a\"\nto = [\"b\"]\nbecause = \"layers\"");
    assert_eq!(code, 1);
    assert_eq!(
        output,
        "a/cli/start.ts imports b/index.ts: a may not import b (layers)\n\
         1 rule checked · 1 forbidden import\n"
    );

    for (rules, expected) in [
        ("[[forbid]]\nform = \"a\"", "unknown field `form`"),
        (
            "[[forbid]]\nfrom = \"typo\"\nto = [\"b\"]",
            "no module is called “typo”",
        ),
    ] {
        let (code, output, error) = check(rules);
        assert_eq!((code, output.as_str()), (1, ""));
        assert!(error.contains(expected), "{error}");
    }
    fs::remove_file(root.join("telescope-rs.toml")).unwrap();
    let (code, _, error) = run(&root, &["check"]);
    assert_eq!(code, 1);
    assert!(error.contains("could not read"), "{error}");
}

#[test]
fn the_project_can_be_exported() {
    let root = create("report-export");
    let (code, output, _) = run(&root, &["--export", "mermaid"]);
    assert_eq!(code, 0);
    assert_eq!(
        output,
        "flowchart TD\n  subgraph layer0[\" \"]\n    m0[\"a\"]\n  end\n  \
         subgraph layer1[\" \"]\n    m1[\"b\"]\n  end\n  m0 -->|1| m1\n"
    );

    let (code, output, _) = run(&root, &["--export", "json"]);
    assert_eq!(code, 0);
    let project: serde_json::Value = serde_json::from_str(&output).unwrap();
    assert_eq!(project["modules"][0]["programs"], serde_json::json!([0]));

    let (code, output, error) = run(&root, &["--export", "json", "--diff", "nope"]);
    assert_eq!((code, output.as_str()), (1, ""));
    assert!(error.contains("could not compare with nope"), "{error}");
}
