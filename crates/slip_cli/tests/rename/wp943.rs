//! `slip rename --free-in <namespace>` (`spec/edits.md` §9.5, §10.1;
//! WP-943): the new name must be free in the named namespaces too.

use super::*;

/// `old::f`, called once, in `src/a.cpp`, which includes the read-only
/// `dep/neu.h` holding `header`.
fn tree(name: &str, header: &str) -> Tree {
    let t = Tree::new(&format!("wp943-{name}"));
    t.write("dep/neu.h", header);
    t.write("src/a.cpp", A);
    t.db(&["src/a.cpp"]);
    t
}

const A: &str = "#include \"../dep/neu.h\"\nnamespace old { int f(int x) { return x; } }\n\
                 int use() { return old::f(1); }\n";

/// `rename --from old::f --to g --write` with `extra`.
fn to_g(t: &Tree, extra: &[&str]) -> Out {
    let plan = t.plan("store");
    let mut args = vec![
        "rename",
        "--plan",
        &plan,
        "--from",
        "old::f",
        "--to",
        "g",
        "--owned",
        "src",
        "--store",
        "store",
        "--relative-to",
        ".",
        "--write",
    ];
    args.extend_from_slice(extra);
    t.slip(&args)
}

/// Refused `name_taken` and by nothing else, `place` the place of the
/// declaration found, and nothing written.
#[track_caller]
fn refused(t: &Tree, extra: &[&str], place: &str) {
    let before = t.snapshot();
    let out = to_g(t, extra);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(out.value("state"), Some("refused"), "{out:?}");
    let refusals: Vec<&str> = out.stdout.lines().filter(|l| l.starts_with("refusal ")).collect();
    assert_eq!(refusals.len(), 1, "{out:?}");
    assert!(refusals[0].starts_with("refusal name_taken: old::f(int)"), "{out:?}");
    assert!(out.has_line(&format!("report note: {place}: ")), "{out:?}");
    assert!(!out.has_line("written "), "{out:?}");
    assert_eq!(t.snapshot(), before, "{out:?}");
}

/// Published: `old::f` is `old::g` in `src/a.cpp`.
#[track_caller]
fn published(t: &Tree, extra: &[&str]) {
    let out = to_g(t, extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.has_line("written 1 file(s)"), "{out:?}");
    assert!(!out.has_line("report "), "{out:?}");
    assert_eq!(t.read("src/a.cpp"), A.replace("f(", "g("));
}

// §9.5: a function of the namespace, in a read-only header.
#[test]
fn s9_5_free_in_refuses_a_name_declared_there() {
    let t = tree("declared", "namespace neu { int g(int); }\n");
    refused(&t, &["--free-in", "neu"], "dep/neu.h:1:21");
    refused(&t, &["--free-in", "::neu"], "dep/neu.h:1:21");
}

// §9.5: without the option the declaration is out of every scope the name
// enters, and the rename is published as before.
#[test]
fn s9_5_without_free_in_the_other_namespace_is_not_asked() {
    published(&tree("without", "namespace neu { int g(int); }\n"), &[]);
}

// §9.5: a macro anywhere the reader sees it.
#[test]
fn s9_5_free_in_refuses_a_macro() {
    let t = tree("macro", "namespace neu { int h(int); }\n#define g 1\n");
    refused(&t, &["--free-in", "neu"], "dep/neu.h:2:9");
}

// §9.5: a name in a namespace the request does not list is no reason.
#[test]
fn s9_5_free_in_ignores_another_namespace() {
    let t = tree("other", "namespace neu { int h(int); }\nnamespace other { int g(int); }\n");
    published(&t, &["--free-in", "neu"]);
}

// §9.5: the name given is matched from the global namespace: `other::neu`
// is not `neu`, and where only it is declared `neu` names nothing.
#[test]
fn s9_5_free_in_ignores_a_namespace_of_that_name_elsewhere() {
    let inner = "namespace other { namespace neu { int g(int); } }\n";
    let t = tree("elsewhere", &format!("namespace neu {{ }}\n{inner}"));
    refused(&t, &["--free-in", "other::neu"], "dep/neu.h:2:39");
    published(&t, &["--free-in", "neu"]);
    let t = tree("elsewhere-only", inner);
    let out = to_g(&t, &["--free-in", "neu"]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert!(out.stderr.contains("no observer declares the namespace `neu`"), "{out:?}");
}

// §9.5: neither do a nested namespace, a class member, a parameter or a
// block of the namespace declare the name in it.
#[test]
fn s9_5_free_in_ignores_scopes_within_the_namespace() {
    let t = tree(
        "within",
        "namespace neu { namespace deep { int g(int); } struct S { int g; }; enum class E { g }; \
         inline int h(int g) { { int g = 1; (void)g; } return g; } }\nnamespace deep { }\n",
    );
    published(&t, &["--free-in", "neu"]);
}

// §9.5: the reader that has the declaration has no subject of the rename.
#[test]
fn s9_5_free_in_asks_a_reader_without_the_subject() {
    let t = tree("reader", "namespace neu { }\n");
    t.write("src/b.cpp", "namespace neu { int g(int) { return 2; } }\n");
    t.db(&["src/a.cpp", "src/b.cpp"]);
    refused(&t, &["--free-in", "neu"], "src/b.cpp:1:21");
}

// §9.5: as above for a macro only that reader sees, and for a namespace
// only that reader declares.
#[test]
fn s9_5_free_in_macro_of_a_reader_without_the_subject() {
    let t = tree("reader-macro", "");
    t.write("src/b.cpp", "#define g 2\nnamespace neu { int h() { return g; } }\n");
    t.db(&["src/a.cpp", "src/b.cpp"]);
    refused(&t, &["--free-in", "neu"], "src/b.cpp:1:9");
}

// §9.5: a namespace no reader declares names nothing: an input error, and
// nothing written; one that is declared does not excuse the other.
#[test]
fn s9_5_free_in_of_no_namespace_is_an_input_error() {
    let t = tree("nowhere", "namespace neu { struct S { }; }\nnamespace al = neu;\n");
    let before = t.snapshot();
    for (args, name) in [
        (&["--free-in", "nowhere"][..], "nowhere"),
        (&["--free-in", "neu", "--free-in", "nowhere"][..], "nowhere"),
        (&["--free-in", "neu::neu"][..], "neu::neu"),
        (&["--free-in", "neu::S"][..], "neu::S"),
        (&["--free-in", "al"][..], "al"),
    ] {
        let out = to_g(&t, args);
        assert_eq!(out.code(), Some(3), "{args:?}: {out:?}");
        let want = format!("no observer declares the namespace `{name}`");
        assert!(out.stderr.contains(&want), "{args:?}: {out:?}");
        assert!(!out.has_line("edits "), "{args:?}: {out:?}");
        assert_eq!(t.snapshot(), before);
    }
}

// §9.5: an inline namespace inside it counts, and may be left out of the
// name of one inside it; a using-declaration, a class, a function template,
// an enumerator, a `using enum`, a friend and a C function declare the name.
#[test]
fn s9_5_free_in_each_way_to_declare_the_name() {
    let cases: [(&str, &str, &str, &str); 11] = [
        ("inline", "namespace neu { inline namespace inner { int g(int); } }", "neu", "1:46"),
        (
            "through",
            "namespace a { inline namespace v { namespace b { int g; } } }",
            "a::b",
            "1:54",
        ),
        (
            "named",
            "namespace a { inline namespace v { namespace b { int g; } } }",
            "a::v::b",
            "1:54",
        ),
        ("reopened", "namespace neu { }\nnamespace neu { int g(int); }", "neu", "2:21"),
        (
            "using",
            "namespace other { int g(int); }\nnamespace neu { using other::g; }",
            "neu",
            "2:30",
        ),
        ("class", "namespace neu { class g { }; }", "neu", "1:23"),
        ("template", "namespace neu { template<class T> T g(T); }", "neu", "1:37"),
        ("enumerator", "namespace neu { enum E { g }; }", "neu", "1:26"),
        ("friend", "namespace neu { struct S { friend int g(S); }; }", "neu", "1:39"),
        ("c", "namespace neu { extern \"C\" { int g(int); } }", "neu", "1:34"),
        ("namespace", "namespace neu { namespace g { } }", "neu", "1:27"),
    ];
    for (name, header, namespace, at) in cases {
        let t = tree(name, &format!("{header}\n"));
        refused(&t, &["--free-in", namespace], &format!("dep/neu.h:{at}"));
    }
}

// §9.5: the option repeated: twice the same is once; of two namespaces the
// second is asked too.
#[test]
fn s9_5_free_in_repeated() {
    let t = tree("twice", "namespace neu { int g(int); }\nnamespace two { }\n");
    refused(&t, &["--free-in", "neu", "--free-in", "neu"], "dep/neu.h:1:21");
    refused(&t, &["--free-in", "two", "--free-in", "neu"], "dep/neu.h:1:21");
    let one = to_g(&t, &["--free-in", "neu"]);
    let twice = to_g(&t, &["--free-in", "neu", "--free-in", "::neu"]);
    assert_eq!(one.id("transform"), twice.id("transform"));
    published(&t, &["--free-in", "two", "--free-in", "two"]);
}

// §9.5, §5.2: with a declaration in the scope the name enters today as
// well, the subject is refused once, each observer counted once.
#[test]
fn s9_5_free_in_beside_todays_name_taken() {
    let t = tree("both", "namespace neu { int g(int); }\nnamespace old { int g(int); }\n");
    refused(&t, &["--free-in", "neu"], "dep/neu.h:1:21");
    let out = to_g(&t, &["--free-in", "neu"]);
    assert!(out.stdout.contains("name_taken: old::f(int) (1 observer(s)"), "{out:?}");
}

// §10.1: `map` takes the option with `--from` and `--to`, and `reduce` of
// its round refuses.
#[test]
fn s10_1_free_in_on_map_then_reduce() {
    let t = tree("map", "namespace neu { int g(int); }\n");
    let plan = t.plan("store");
    let map = |namespace: &str| {
        let args = ["map", "--plan", &plan, "--from", "old::f", "--to", "g", "--free-in"];
        let out = t.slip(&[&args[..], &[namespace, "--owned", "src", "--store", "store"]].concat());
        assert_eq!(out.code(), Some(0), "{out:?}");
        let round = out.value("round").unwrap().to_owned();
        t.slip(&["reduce", "--plan", &plan, "--round", &round, "--store", "store"])
    };
    let out = map("neu");
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.has_line("refusal name_taken: old::f(int)"), "{out:?}");
    let out = map("nowhere");
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert!(out.stderr.contains("no observer declares the namespace `nowhere`"), "{out:?}");
}

// §10.1: what is no qualified name is a usage error naming the option.
#[test]
fn s10_1_free_in_usage() {
    let t = tree("usage", "namespace neu { }\n");
    for bad in ["", "::", "neu::", "neu::1", "namespace", "neu ::x"] {
        let out = to_g(&t, &["--free-in", bad]);
        assert_eq!(out.code(), Some(2), "{bad:?}: {out:?}");
        assert!(out.stderr.contains(&format!("`--free-in`: `{bad}`: ")), "{bad:?}: {out:?}");
    }
    let script = ["map", "--db", "cdb.json", "--transform", "t.cpp", "--owned", "src"];
    let out = t.slip(&[&script[..], &["--free-in", "neu"]].concat());
    assert_eq!(out.code(), Some(2), "{out:?}");
    assert!(out.stderr.contains("`--free-in` needs `--from` and `--to`"), "{out:?}");
}

// §9.5: `using enum` puts the enumerators' names in the namespace without
// a row of its own for each; the place is the enumeration it names. One of
// another enumeration, or in another namespace, takes nothing.
#[test]
fn s9_5_free_in_using_enum() {
    let cxx20 = |name: &str, header: &str| {
        let t = tree(name, header);
        t.write("cdb.json", &t.read("cdb.json").replace("c++17", "c++20"));
        t
    };
    let other = "namespace other { enum class E { g }; enum class F { h }; using A = E; }\n";
    let t = cxx20("using-enum", &format!("{other}namespace neu {{ using enum other::E; }}\n"));
    refused(&t, &["--free-in", "neu"], "dep/neu.h:2:35");
    let t = cxx20("using-alias", &format!("{other}namespace neu {{ using enum other::A; }}\n"));
    refused(&t, &["--free-in", "neu"], "dep/neu.h:2:35");
    let apart = "namespace neu { using enum other::F; }\nnamespace two { using enum other::E; }\n";
    let t = cxx20("using-apart", &format!("{other}{apart}"));
    published(&t, &["--free-in", "neu"]);
}

// §9.5: the rarer ways a declaration puts the name in the namespace, two
// written through a macro included: the place is then the argument.
#[test]
fn s9_5_free_in_rare_declarations() {
    let cases: [(&str, &str, &str); 13] = [
        ("binding", "struct P { int a, b; }; namespace neu { auto [h, g] = P{1, 2}; }", "1:50"),
        ("elaborated", "namespace neu { struct g *p; }", "1:24"),
        ("parameter", "namespace neu { void h(struct g *); }", "1:31"),
        ("friend-class", "namespace neu { struct S { friend class g; }; }", "1:41"),
        ("anonymous", "namespace neu { static union { int g; char h; }; }", "1:36"),
        ("alias", "namespace neu { using g = int; }", "1:23"),
        ("typedef", "namespace neu { typedef int g; }", "1:29"),
        ("ns-alias", "namespace other { } namespace neu { namespace g = other; }", "1:47"),
        ("c-line", "namespace neu { extern \"C\" int g(int); }", "1:32"),
        ("local", "namespace neu { inline void h() { extern int g; } }", "1:46"),
        ("outside", "namespace neu { int g(int); } int neu::g(int);", "1:21"),
        ("argument", "#define D(n) int n(int);\nnamespace neu { D(g) }", "2:19"),
        ("pasted", "#define D(a, b) int a##b(int);\nnamespace neu { D(,g) }", "2:20"),
    ];
    for (name, header, at) in cases {
        let t = tree(name, &format!("{header}\n"));
        refused(&t, &["--free-in", "neu"], &format!("dep/neu.h:{at}"));
    }
}

// §9.5: an unnamed namespace inside it is another scope, as it is to
// `name_taken`.
#[test]
fn s9_5_free_in_leaves_an_unnamed_namespace_out() {
    let t = tree("unnamed", "namespace neu { namespace { int g; } }\n");
    published(&t, &["--free-in", "neu"]);
}
