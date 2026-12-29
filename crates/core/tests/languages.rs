//! Projects in languages that the user added, and in one that nobody described.

// Helper functions are not `#[test]`, and clippy.toml only covers those.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use telescope_rs_core::languages::{self, LanguageError};
use telescope_rs_core::model::{Languages, Project, Relations, Symbol, SymbolKind};
use telescope_rs_core::{query, scan, source, symbols};

fn create(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("languages")
        .join(name);
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    for (path, content) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    root
}

/// The descriptions that come with the repository.
fn shipped() -> Languages {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../languages");
    let (languages, errors) = languages::load(&folder);
    assert!(errors.is_empty(), "{errors:?}");
    languages
}

fn open(name: &str, languages: &Languages, files: &[(&str, &str)]) -> Project {
    scan::scan(&create(name, files), 90, languages, |_| {}).unwrap()
}

/// `from -> to`, in the order of the files.
fn links(project: &Project) -> Vec<String> {
    let name = |index: usize| project.files[index].path.display().to_string();
    let files = project.imports.imports.iter().enumerate();
    files
        .flat_map(|(from, to)| {
            to.iter()
                .map(move |to| format!("{} -> {}", name(from), name(to.0 as usize)))
        })
        .collect()
}

fn libraries(project: &Project) -> Vec<&str> {
    let all = project.imports.external.iter().flatten();
    let mut all: Vec<_> = all.map(String::as_str).collect();
    all.sort_unstable();
    all.dedup();
    all
}

fn names(project: &Project) -> Vec<&str> {
    let modules = project.modules.iter();
    modules.map(|module| module.name.as_str()).collect()
}

/// `kind name depth`, of what `path` declares.
fn declared(project: &Project, path: &str) -> Vec<String> {
    let source = source::read(&project.languages, &project.root.join(path)).unwrap();
    let outline = source.outline.iter();
    outline
        .map(|item| {
            let lines = item.last_line - item.line + 1;
            format!(
                "{}{:?} {} {lines}",
                "  ".repeat(item.depth),
                item.kind,
                item.name
            )
        })
        .collect()
}

#[test]
fn python() {
    let project = open(
        "python",
        &shipped(),
        &[
            (
                "pyproject.toml",
                "[project]\nname = \"shop\"\ndescription = \"Sells things\"\n",
            ),
            ("src/shop/__init__.py", "from .cart import Cart\n"),
            (
                "src/shop/cart.py",
                "import os, json\nimport requests\nfrom shop.price import (\n    Price,\n    total as t,\n)\nfrom . import text  # from .nothing import x\n\n\nclass Cart:\n    \"\"\"class Fake:\"\"\"\n\n    def add(\n        self,\n    ):\n        def inner(): pass\n        return 1\n\ndef _hidden():\n    pass\n",
            ),
            ("src/shop/price.py", "class Price: pass\n"),
            ("src/shop/text.py", ""),
            (
                "tests/test_cart.py",
                "from shop.cart import Cart\nimport shop\n",
            ),
            ("venv/pyvenv.cfg", ""),
            ("venv/lib/other.py", "import shop\n"),
        ],
    );
    assert_eq!(
        links(&project),
        [
            "src/shop/__init__.py -> src/shop/cart.py",
            "src/shop/cart.py -> src/shop/price.py",
            "src/shop/cart.py -> src/shop/text.py",
            "tests/test_cart.py -> src/shop/__init__.py",
            "tests/test_cart.py -> src/shop/cart.py",
        ]
    );
    assert_eq!(libraries(&project), ["requests"]);
    assert_eq!(
        declared(&project, "src/shop/cart.py"),
        ["Class Cart 8", "  Method add 5", "Function _hidden 2"]
    );
}

#[test]
fn a_python_package_opened_alone_knows_its_own_name() {
    let files = [
        ("__init__.py", ""),
        ("a.py", "from alone import b\nimport alone.c\n"),
        ("b.py", ""),
        ("c.py", ""),
    ];
    let project = open("alone", &shipped(), &files);
    assert_eq!(links(&project), ["a.py -> b.py", "a.py -> c.py"]);
}

#[test]
fn go() {
    let project = open(
        "go",
        &shipped(),
        &[
            ("go.mod", "module example.com/shop\n\ngo 1.24\n"),
            (
                "main.go",
                "package main\n\nimport (\n\t\"fmt\"\n\t\"github.com/spf13/cobra/doc\"\n\t\"example.com/shop/cart\"\n)\n\nfunc main() { fmt.Println(cart.New(), help(), doc.X) }\n",
            ),
            (
                "help.go",
                "package main\n\nfunc help() string { return \"New\" }\n",
            ),
            (
                "cart/cart.go",
                "package cart\n\ntype Cart struct {\n\titems []Item\n}\n\nfunc New() *Cart { return nil }\n\nfunc (c *Cart) Add(i Item) {\n}\n",
            ),
            ("cart/item.go", "package cart\n\ntype Item struct{}\n"),
            ("cart/other.go", "package cart\n\nfunc Other() {}\n"),
        ],
    );
    assert_eq!(
        links(&project),
        [
            "cart/cart.go -> cart/item.go",
            "main.go -> cart/cart.go",
            "main.go -> help.go",
        ]
    );
    assert_eq!(libraries(&project), ["github.com/spf13/cobra"]);
    assert_eq!(
        declared(&project, "cart/cart.go"),
        ["Struct Cart 3", "Function New 1", "Method Add 2"]
    );
}

#[test]
fn java_and_kotlin_see_each_other() {
    let project = open(
        "jvm",
        &shipped(),
        &[
            (
                "pom.xml",
                "<project>\n  <parent>\n    <artifactId>parent</artifactId>\n  </parent>\n  <artifactId>shop</artifactId>\n</project>\n",
            ),
            (
                "src/main/java/com/shop/cart/Cart.java",
                "package com.shop.cart;\n\nimport com.shop.price.Price;\nimport java.util.List;\nimport org.slf4j.Logger;\n\npublic class Cart {\n    private final List<Item> items = new ArrayList<>();\n\n    public Cart() {}\n\n    public Map<String, Item> add(Item item)\n            throws Exception {\n        return other(item);\n    }\n\n    enum State { OPEN }\n}\n",
            ),
            (
                "src/main/java/com/shop/cart/Item.java",
                "package com.shop.cart;\n\npublic record Item(String name) {}\n",
            ),
            (
                "src/main/java/com/shop/price/Price.kt",
                "package com.shop.price\n\nimport com.shop.cart.*\n\ndata class Price(val item: Item)\n\nfun Price.show() = 1\n",
            ),
        ],
    );
    assert_eq!(
        links(&project),
        [
            "src/main/java/com/shop/cart/Cart.java -> src/main/java/com/shop/cart/Item.java",
            "src/main/java/com/shop/cart/Cart.java -> src/main/java/com/shop/price/Price.kt",
            "src/main/java/com/shop/price/Price.kt -> src/main/java/com/shop/cart/Item.java",
        ]
    );
    assert_eq!(libraries(&project), ["org.slf4j"]);
    assert_eq!(names(&project), ["cart", "price"]);
    assert_eq!(
        declared(&project, "src/main/java/com/shop/cart/Cart.java"),
        [
            "Class Cart 12",
            "  Method Cart 1",
            "  Method add 4",
            "  Enum State 1"
        ]
    );
}

#[test]
fn csharp() {
    let project = open(
        "csharp",
        &shipped(),
        &[
            (
                "Shop.Core/Shop.Core.csproj",
                "<Project><PropertyGroup><Description>The rules</Description></PropertyGroup></Project>",
            ),
            (
                "Shop.Core/Money.cs",
                "namespace Shop;\n\npublic readonly record struct Money(int Cents);\n",
            ),
            (
                "Shop.Core/Cart.cs",
                "using System.Linq;\nnamespace Shop.Core\n{\n    public class Cart\n    {\n        public Money Total() => new Money(1);\n    }\n}\n",
            ),
            ("Shop.Web/Shop.Web.csproj", "<Project></Project>"),
            (
                "Shop.Web/Program.cs",
                "using Shop.Core;\nusing Serilog;\n\nvar cart = new Cart();\n",
            ),
        ],
    );
    assert_eq!(
        links(&project),
        [
            "Shop.Core/Cart.cs -> Shop.Core/Money.cs",
            "Shop.Web/Program.cs -> Shop.Core/Cart.cs",
        ]
    );
    assert_eq!(names(&project), ["Shop.Core", "Shop.Web"]);
    assert_eq!(project.modules[0].summary.as_deref(), Some("The rules"));
    assert_eq!(libraries(&project), ["Serilog"]);
    assert_eq!(
        declared(&project, "Shop.Core/Cart.cs"),
        ["Module Shop.Core 7", "  Class Cart 4", "    Method Total 1"]
    );
}

#[test]
fn csharp_members() {
    let text = r#"namespace Shop;

public delegate void Sold(int cents);

public class Cart
{
    private const int Most = 10;
    private readonly List<Item> _items = new();
    int _count;
    public static Dictionary<string, List<int>>? Index, Other;
    public event Sold? OnSold;
    [Key] public int Id { get; set; }
    public required string Name
    {
        get => _name;
        set => _name = value;
    }
    public bool IsFull => _items.Count == Most;
    int ICart.Total { get; } = 0;

    public int Add(Item item)
    {
        const int step = 1;
        var next = _count + step;
        Item? last = null;
        _count = next;
        return next;
    }
}
"#;
    let project = open("csharp-members", &shipped(), &[("Cart.cs", text)]);
    assert_eq!(
        declared(&project, "Cart.cs"),
        [
            "Module Shop 1",
            "TypeAlias Sold 1",
            "Class Cart 25",
            "  Constant Most 1",
            "  Field _items 1",
            "  Field _count 1",
            "  Field Index 1",
            "  Field OnSold 1",
            "  Field Id 1",
            "  Field Name 5",
            "  Field IsFull 1",
            "  Field Total 1",
            "  Method Add 8"
        ]
    );
}

/// What C# 12 to 15 added, and what is easy to miss.
#[test]
fn csharp_newer_syntax() {
    let text = r#"namespace Shop;

public union Pet(Cat, Dog);
public closed class Shape { }
public record struct Size(int W, int H);

public class Money(int cents)
{
    public string Name { get => field; set => field = value; }
    public static Money operator +(Money a, Money b) => a;
    public static implicit operator int(Money m) => 0;
    public int this[int i] => i;
    static Money() { }
    Money() : this(0) { }
    public (int Min, int Max) Range() => (0, 1);
    public ref readonly int Peek() => ref _cents;
    public Dictionary<string, (int, int)> Map { get; init; }
    [Obsolete] public void Old() { }
}

public static class Extensions
{
    extension<T>(IEnumerable<T> source)
    {
        public bool IsEmpty => !source.Any();
    }
}
"#;
    let project = open("csharp-newer", &shipped(), &[("Money.cs", text)]);
    assert_eq!(
        declared(&project, "Money.cs"),
        [
            "Module Shop 1",
            "Struct Pet 1",
            "Class Shape 1",
            "Struct Size 1",
            "Class Money 13",
            "  Field Name 1",
            "  Method operator + 1",
            "  Method operator int 1",
            "  Field this 1",
            "  Method Money 1",
            "  Method Money 1",
            "  Method Range 1",
            "  Method Peek 1",
            "  Field Map 1",
            "  Method Old 1",
            "Class Extensions 7",
            "  Field IsEmpty 1"
        ]
    );
}

#[test]
fn c_and_cpp() {
    let project = open(
        "c",
        &shipped(),
        &[
            (
                "include/shop/cart.h",
                "#pragma once\nstruct cart {\n  int items;\n};\nint total(struct cart *c);\n",
            ),
            (
                "src/cart.c",
                "#include <stdio.h>\n#include <shop/cart.h>\n#include \"util.h\"\n\n// int fake() {}\nint total(struct cart *c)\n{\n  if (c) { return 1; }\n  return 0;\n}\n\nstatic void helper(void) {\n}\n",
            ),
            ("src/util.h", "#define SIZE 10\n"),
        ],
    );
    assert_eq!(
        links(&project),
        [
            "src/cart.c -> include/shop/cart.h",
            "src/cart.c -> src/util.h"
        ]
    );
    assert_eq!(
        declared(&project, "src/cart.c"),
        ["Function total 5", "Function helper 2"]
    );
    assert_eq!(declared(&project, "include/shop/cart.h"), ["Struct cart 3"]);
}

#[test]
fn ruby() {
    let project = open(
        "ruby",
        &shipped(),
        &[
            (
                "lib/shop.rb",
                "require \"json\"\nrequire \"sinatra/base\"\nrequire_relative \"shop/cart\"\nrequire \"shop/item\"\n",
            ),
            (
                "lib/shop/cart.rb",
                "module Shop\n  class Cart < Base\n    LIMIT = 3\n\n    def empty?\n      true\n    end\n\n    def self.build = new\n  end\nend\n",
            ),
            (
                "lib/shop/item.rb",
                "module Shop\n  class Item\n    def cart = Cart.new\n  end\nend\n",
            ),
        ],
    );
    assert_eq!(
        links(&project),
        [
            "lib/shop/item.rb -> lib/shop/cart.rb",
            "lib/shop.rb -> lib/shop/cart.rb",
            "lib/shop.rb -> lib/shop/item.rb",
        ]
    );
    assert_eq!(libraries(&project), ["sinatra"]);
    assert_eq!(
        declared(&project, "lib/shop/cart.rb"),
        [
            "Module Shop 11",
            "  Class Cart 9",
            "    Constant LIMIT 1",
            "    Method empty? 3",
            "    Method build 1",
        ]
    );
}

#[test]
fn php() {
    let project = open(
        "php",
        &shipped(),
        &[
            ("composer.json", "{ \"name\": \"acme/shop\" }"),
            (
                "src/Cart.php",
                "<?php\nnamespace App;\n\nuse App\\Models\\{Item, Price as P};\nuse Monolog\\Logger;\n\nfinal class Cart\n{\n    private function add(Item $item): void\n    {\n    }\n}\n",
            ),
            (
                "src/Models/Item.php",
                "<?php\nnamespace App\\Models;\n\nclass Item { public Price $price; }\n",
            ),
            (
                "src/Models/Price.php",
                "<?php\nnamespace App\\Models;\n\nclass Price {}\n",
            ),
            ("vendor/autoload.php", "<?php\n"),
        ],
    );
    assert_eq!(
        links(&project),
        [
            "src/Cart.php -> src/Models/Item.php",
            "src/Cart.php -> src/Models/Price.php",
            "src/Models/Item.php -> src/Models/Price.php",
        ]
    );
    assert_eq!(libraries(&project), ["Monolog"]);
    assert_eq!(
        declared(&project, "src/Cart.php"),
        ["Class Cart 6", "  Method add 3"]
    );
}

#[test]
fn swift() {
    let project = open(
        "swift",
        &shipped(),
        &[
            (
                "Package.swift",
                "// swift-tools-version: 6.0\nimport PackageDescription\nlet package = Package(\n    name: \"shop\")\n",
            ),
            (
                "Sources/Core/Cart.swift",
                "import Foundation\n\npublic struct Cart {\n    let item: Item\n}\n\nextension Cart: Showable {\n    func show() {}\n}\n",
            ),
            (
                "Sources/Core/Item.swift",
                "struct Item {}\nprotocol Showable {}\n",
            ),
            (
                "Sources/App/main.swift",
                "import Core\nimport Vapor\n\nlet cart = Cart()\n",
            ),
        ],
    );
    assert_eq!(
        links(&project),
        [
            "Sources/App/main.swift -> Sources/Core/Cart.swift",
            "Sources/Core/Cart.swift -> Sources/Core/Item.swift",
        ]
    );
    assert_eq!(
        declared(&project, "Sources/Core/Cart.swift"),
        ["Struct Cart 3", "Impl Cart 3", "  Method show 1"]
    );
}

#[test]
fn javascript_is_read_with_its_grammar() {
    let project = open(
        "javascript",
        &Languages::default(),
        &[
            ("package.json", "{ \"name\": \"shop\" }"),
            (
                "src/index.js",
                "import { Cart } from './cart.js';\nimport React from 'react';\n",
            ),
            (
                "src/cart.js",
                "export class Cart {}\nconst { x } = require('./x');\n",
            ),
            (
                "src/view.jsx",
                "import { Cart } from './cart';\nexport const View = () => <Cart />;\n",
            ),
            ("src/x.js", ""),
        ],
    );
    assert_eq!(
        links(&project),
        [
            "src/cart.js -> src/x.js",
            "src/index.js -> src/cart.js",
            "src/view.jsx -> src/cart.js",
        ]
    );
    assert_eq!(libraries(&project), ["react"]);
}

#[test]
fn a_language_that_nobody_described_opens_too() {
    let project = open(
        "unknown",
        &Languages::default(),
        &[
            (
                "lib/shop/cart.ex",
                "defmodule Shop.Cart do\n  alias Shop.Item\n  import Enum\n\n  # def fake do\n  def add(item) do\n    item\n  end\nend\n",
            ),
            ("lib/shop/item.ex", "defmodule Shop.Item do\nend\n"),
            (
                "web/a.lua",
                "local cart = require(\"web.b\")\nlocal function run()\nend\n",
            ),
            ("web/b.lua", "return {}\n"),
            ("web/noise.xyz", "\0\0binary"),
        ],
    );
    assert_eq!(
        links(&project),
        [
            "lib/shop/cart.ex -> lib/shop/item.ex",
            "web/a.lua -> web/b.lua"
        ]
    );
    assert_eq!(project.files.len(), 4);
    // Nothing is said about what was only guessed.
    assert!(libraries(&project).is_empty());
    assert_eq!(
        declared(&project, "lib/shop/cart.ex"),
        ["Module Shop.Cart 9", "  Function add 3"]
    );
    assert_eq!(declared(&project, "web/a.lua"), ["Function run 2"]);
}

#[test]
fn symbols_without_a_server_come_from_the_text() {
    let project = open(
        "symbols",
        &shipped(),
        &[
            ("cart.py", "class Cart:\n    def add(self):\n        pass\n"),
            (
                "main.py",
                "from cart import Cart\n\nCart().add()\npadding = 1\n",
            ),
            ("other.py", "add()\n"),
        ],
    );
    let file = query::file_at(&project, Path::new("cart.py")).unwrap();
    let outline = symbols::outline(&project, file).unwrap();
    let shape = |symbol: &Symbol| (symbol.kind, symbol.parent, symbol.location.column);
    assert_eq!(
        outline.symbols.iter().map(shape).collect::<Vec<_>>(),
        [
            (SymbolKind::Class, None, 7),
            (SymbolKind::Method, Some(0), 9)
        ]
    );
    // `other.py` does not import the file: its `add` is another one.
    let Relations::Mentions(places) = symbols::relations(&project, file, &outline.symbols[1])
    else {
        panic!("without a server there are only mentions");
    };
    let places = places.iter();
    assert_eq!(
        places.map(|place| place.label.as_str()).collect::<Vec<_>>(),
        ["Cart().add()"]
    );
}

#[test]
fn languages_are_added_and_removed() {
    let root = create(
        "settings",
        &[
            ("lua.toml", "name = \"Lua\"\nfiles = [\"lua\"]\n"),
            ("typo.toml", "name = \"X\"\nfiles = []\nfile = 1\n"),
            ("regex.toml", "name = \"X\"\nfiles = []\nlibrary = \"(\"\n"),
        ],
    );
    let folder = root.join("languages");
    assert_eq!(languages::load(&folder).0, Languages::default());
    assert_eq!(
        languages::add(&folder, &root.join("lua.toml"))
            .unwrap()
            .name,
        "Lua"
    );
    for invalid in ["typo.toml", "regex.toml"] {
        let error = languages::add(&folder, &root.join(invalid));
        assert!(matches!(error, Err(LanguageError::Invalid { .. })));
    }
    // One bad file breaks nothing.
    fs::copy(root.join("typo.toml"), folder.join("a.toml")).unwrap();
    let (languages, errors) = languages::load(&folder);
    assert_eq!((languages.added.len(), errors.len()), (1, 1));

    for wrong in ["../lua", "nothing", ""] {
        let error = languages::remove(&folder, wrong);
        assert!(matches!(error, Err(LanguageError::NotFound(_))), "{wrong}");
    }
    languages::remove(&folder, "lua").unwrap();
    assert!(root.join("lua.toml").exists());
    assert!(languages::load(&folder).0.added.is_empty());
}
