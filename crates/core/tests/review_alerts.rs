//! What the review tells about a change in C#, a language that is only described: nothing here
//! has a grammar.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use telescope_rs_core::languages;
use telescope_rs_core::model::{Diff, Language, Project, Signal, SignalKind, Skip};
use telescope_rs_core::review::brief;
use telescope_rs_core::scan;
use telescope_rs_core::scan::diff::{self, Against};

const LONG: &str = "        var total = 0;
        foreach (var item in items)
        {
            total += item.Price;
            total -= item.Discount;
        }
        total += Freight(items);
        log.Write(total);
        return total;
";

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

fn project_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    run(&root, &["init", "-q", "-b", "main"]);
    run(&root, &["config", "init.defaultBranch", "main"]);
    for (path, text) in files {
        write(&root, path, text);
    }
    run(&root, &["add", "."]);
    run(&root, &["commit", "-q", "-m", "Start"]);
    root
}

fn read(root: &Path) -> (Project, Option<Diff>) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../languages");
    let (languages, errors) = languages::load(&folder);
    assert!(errors.is_empty(), "{errors:?}");
    let project = scan::scan(root, 0, &languages, |_| {}).unwrap();
    assert!(
        project
            .files
            .iter()
            .all(|file| file.language != Language::Unknown)
    );
    let diff = diff::compare_read(&project, &[], &Against::Work).unwrap();
    (project, diff)
}

fn class(name: &str, body: &str) -> String {
    format!("using System;\n\nnamespace Shop;\n\npublic class {name}\n{{\n{body}}}\n")
}

fn test(name: &str, body: &str) -> String {
    format!(
        "    [Fact]\n    [Trait(\"kind\", \"unit\")]\n    public async Task {name}()\n    {{\n{body}    }}\n\n"
    )
}

/// Something that catches an error and does `body`.
fn caught(body: &str) -> String {
    format!(
        "    void Run()\n    {{\n        try\n        {{\n            Save();\n        }}\n        catch (Exception e)\n        {{\n{body}        }}\n    }}\n"
    )
}

#[test]
fn a_change_in_a_described_language_is_understood() {
    let cart = |total: &str| {
        class(
            "Cart",
            &format!("    public int Total({total})\n    {{\n        return 1;\n    }}\n"),
        )
    };
    let kept = test(
        "Adds",
        "        var cart = new Cart();\n        Assert.Equal(1, cart.Total(1));\n        Assert.Equal(2, cart.Total(2));\n",
    );
    let gone = test(
        "Refuses_negative",
        "        var cart = new Cart();\n        Assert.Throws<Exception>(() => cart.Total(-1));\n",
    );
    let sum = format!("    public int Sum(List<Item> items)\n    {{\n{LONG}    }}\n");
    let root = project_with(
        "alerts-csharp",
        &[
            ("Cart.cs", &cart("int a")),
            ("Orders.cs", &class("Orders", &sum)),
            (
                "Page.cs",
                &class(
                    "Page",
                    "    public int Show(Cart cart)\n    {\n        return cart.Total(5);\n    }\n",
                ),
            ),
            ("CartTests.cs", &class("CartTests", &(kept + &gone))),
            ("Main.Designer.cs", &class("Main", "")),
            ("Log.cs", &class("Log", &caught("            Tell();\n"))),
        ],
    );
    write(&root, "Cart.cs", &cart("int a, Dictionary<string, int> b"));
    write(&root, "Log.cs", &class("Log", &caught("")));
    let weaker = test(
        "Adds",
        "        var cart = new Cart();\n        Assert.Equal(1, cart.Total(1, null));\n",
    );
    write(&root, "CartTests.cs", &class("CartTests", &weaker));
    let same = sum.replace("Sum", "Everything");
    let quiet = "    public void Save()\n    {\n        try\n        {\n            Write();\n        }\n        catch (Exception)\n        {\n        }\n        try\n        {\n            Write();\n        }\n        catch (OperationCanceledException) { }\n    }\n";
    write(
        &root,
        "Invoices.cs",
        &class("Invoices", &(same.clone() + quiet)),
    );
    write(&root, "Main.Designer.cs", &class("Main", &(same + quiet)));

    let (_, diff) = read(&root);
    let review = diff.unwrap().review;
    let told: Vec<_> = review
        .signals
        .iter()
        .map(|it| (it.kind, it.path.to_str().unwrap(), &*it.text))
        .collect();
    assert_eq!(
        told,
        [
            (SignalKind::LeftBehind, "Cart.cs", "Cart.Total"),
            (SignalKind::TestGone, "CartTests.cs", "Refuses_negative"),
            (
                SignalKind::FewerChecks,
                "CartTests.cs",
                "Adds: 2 before, 1 now"
            ),
            (
                SignalKind::ErrorSwallowed,
                "Invoices.cs",
                "catch (Exception)"
            ),
            (SignalKind::ErrorSwallowed, "Log.cs", "catch (Exception e)"),
            (SignalKind::Copied, "Invoices.cs", "Everything"),
        ]
    );
    let places = |signal: &Signal| signal.also.clone();
    assert_eq!(places(&review.signals[0]), [(PathBuf::from("Page.cs"), 9)]);
    assert_eq!(review.signals[5].also[0].0, PathBuf::from("Orders.cs"));
    assert_eq!(
        review.skipped,
        [(PathBuf::from("Main.Designer.cs"), Skip::Generated)]
    );

    let brief = brief::brief(&review);
    assert_eq!((brief.alerts.len(), brief.serious), (6, 5));
    // Not the generated one.
    assert_eq!((brief.careful.len(), brief.others), (4, 0));
}

#[test]
fn what_is_being_worked_on_is_found_without_asking() {
    let root = project_with("alerts-work", &[("A.cs", &class("A", ""))]);
    assert!(read(&root).1.is_none());

    write(&root, "A.cs", &class("A", "    int a;\n"));
    assert_eq!(read(&root).1.unwrap().base, "HEAD");

    run(&root, &["switch", "-qc", "work"]);
    run(&root, &["commit", "-qam", "Change"]);
    assert_eq!(read(&root).1.unwrap().base, "main");
}

#[test]
fn the_base_is_the_default_branch_of_the_remote_whatever_its_name() {
    let server = project_with("alerts-server", &[("A.cs", &class("A", ""))]);
    run(&server, &["branch", "-m", "trunk"]);
    let root = server.with_file_name("alerts-clone");
    let _ = fs::remove_dir_all(&root);
    let to = root.to_str().unwrap();
    run(&server, &["clone", "-q", server.to_str().unwrap(), to]);
    // Nearer, and with a name that many projects use, but not the default one.
    run(&root, &["switch", "-qc", "main"]);
    write(&root, "A.cs", &class("A", "    int a;\n"));
    run(&root, &["commit", "-qam", "Change"]);
    run(&root, &["push", "-q", "origin", "main"]);
    run(&root, &["switch", "-qc", "work"]);
    assert_eq!(read(&root).1.unwrap().base, "origin/trunk");

    // Who did not clone, such as a CI, does not have it written down.
    run(&root, &["remote", "set-head", "origin", "--delete"]);
    assert_eq!(read(&root).1.unwrap().base, "origin/trunk");
}

#[test]
fn a_package_is_new_only_if_the_project_had_it_nowhere() {
    let asks = |names: &[&str]| {
        let lines = names
            .iter()
            .map(|name| format!("<PackageReference Include=\"{name}\" Version=\"1\" />\n"));
        format!("<Project>\n{}</Project>\n", lines.collect::<String>())
    };
    let root = project_with(
        "alerts-packages",
        &[
            ("A/A.csproj", &asks(&["Known"])),
            ("A/A.cs", &class("A", "")),
            ("B/B.csproj", &asks(&[])),
        ],
    );
    write(&root, "A/A.csproj", &asks(&["Known", "Fresh"]));
    write(&root, "B/B.csproj", &asks(&["Known", "Fresh"]));
    let signals = read(&root).1.unwrap().review.signals;
    let told: Vec<_> = signals.iter().map(|it| (it.kind, &*it.text)).collect();
    assert_eq!(told, [(SignalKind::NewDependency, "Fresh")]);
}
