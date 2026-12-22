//! WP-571. What the gates do with an image once some image of the run split
//! a mover, and which stale rows can stop a run (`spec/landed/migrate/WP-477.md`).
use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::wp571_split::{LADDERS, OPEN, USER, WRAP, migrate};
use super::*;

/// `f` is declared and defined by one macro, in openings only the first of
/// which an edit reaches.
const BOTH: &str = "#define BOTH(N) OPEN { void f(); } namespace N { void f() {} }\nBOTH(legacy)\n";

/// The repair pins `hv`, and the next image moves its caller. There `look`
/// finds the generic overload only. Every reader parses, but verify does not
/// accept the one that instantiates `look`, so nothing is published.
#[test]
fn wp571_a_pinned_split_must_not_change_an_instantiation() {
    let types = "namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } \
                 template<class T> int look(T t) { return hv(t); } }\n";
    let both = "#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }\n";
    let main = format!(
        "{OPEN}{types}{both}BOTH(legacy)\nint main() {{ return legacy::look(legacy::N{{3}}) - 3; }}\n"
    );
    // The same with the caller in a file of its own.
    let other = format!("{OPEN}{both}#include \"n.h\"\nBOTH(legacy)\nint main() {{ return 0; }}\n");
    let caller = "#include \"n.h\"\nnamespace legacy { int hv(N); }\n\
                  int go() { return legacy::look(legacy::N{3}); }\n";
    let extra = [("b.cpp", caller), ("n.h", types)];
    let passes: &[&str] = &["--site-ladders", "--passes", "2"];
    for (name, main, extra, options) in [
        ("one", &main, &[][..], LADDERS),
        ("passes", &main, &[][..], passes),
        ("two", &other, &extra[..], LADDERS),
    ] {
        let run = migrate(&format!("wp571-pinned-{name}"), main, extra, "", options, None);
        assert_eq!(run.stop(), "split_unverified", "{name}: {:?}", run.summary);
        assert!(run.patch.is_empty(), "{name}: {}", run.patch);
        assert!(run.side("movers").is_empty(), "{name}: {:?}", run.summary);
        let [(entity, Some(_))] = run.splits("direct")[..] else { panic!("{:?}", run.summary) };
        assert!(entity.starts_with("legacy::hv("), "{name}: {entity}");
        assert!(run.declared.is_none(), "{name}");
    }
    // The ordinary plan keeps `N` with its overload, and no image splits it.
    let run = migrate("wp571-pinned-ordinary", &main, &[], "", &[], None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert!(run.patch.contains("acme::look(legacy::N{3})"), "{}", run.patch);
    assert!(rows(&run.summary, "refutations").is_empty(), "{:?}", run.summary);
}

/// Verify accepts the reader of `b.cpp` by outcome: only one part of its
/// directive pair can name both namespaces (WP-492). That is enough after
/// a split too.
#[test]
fn wp571_a_reader_accepted_by_outcome_still_publishes() {
    let main = format!("{OPEN}{BOTH}int go();\nint main() {{ legacy::f(); return go() - 3; }}\n");
    let keep = "namespace legacy { inline int stays() { return 0; } namespace sub { \
                struct Delta { int v; }; struct Big { int v; operator Delta() const; }; \
                inline int x() { return 0; } } }\n";
    let other = "#include \"dep/keep.h\"\nnamespace legacy { int moves() { return 1; } }\n\
                 namespace legacy { namespace sub { int y() { return 2; } } }\n\
                 using namespace legacy;\nusing namespace sub;\n\
                 sub::Big::operator Delta() const { return Delta{v}; }\n\
                 int go() { return moves() + x() + y(); }\n";
    let extra = [("b.cpp", other), ("dep/keep.h", keep)];
    let run = migrate("wp571-by-outcome", &main, &extra, "", LADDERS, None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert!(run.patch.contains("+namespace acme { int moves()"), "{}", run.patch);
    assert!(run.patch.contains("\n using namespace legacy;"), "{}", run.patch);
    let [("legacy::f()", Some(_))] = run.splits("direct")[..] else { panic!("{:?}", run.summary) };
}

/// The two halves of a function with C language linkage are one entity
/// ([dcl.link]/6), so the image that parts them is the same program.
#[test]
fn wp571_a_c_linkage_function_may_split() {
    let both = "#define BOTH(N) OPEN { extern \"C\" int f(); } \
                namespace N { extern \"C\" int f() { return 3; } }\nBOTH(legacy)\n";
    let main = format!("{OPEN}{both}");
    let user =
        "namespace legacy { extern \"C\" int f(); }\nint main() { return legacy::f() - 3; }\n";
    let run = migrate("wp571-c-linkage", &main, &[("b.cpp", user)], "", LADDERS, None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert!(run.patch.contains("+#define OPEN namespace acme"), "{}", run.patch);
    assert!(run.patch.contains("\n BOTH(legacy)"), "{}", run.patch);
    assert!(run.patch.contains("acme::f()"), "{}", run.patch);
    assert!(rows(&run.summary, "refutations").is_empty(), "{:?}", run.summary);
}

/// More rows than a reader lists, all of using-shadows, which no plan moves
/// by themselves. They stay by design and stop nothing.
#[test]
fn wp571_more_stale_shadows_than_a_reader_lists() {
    let names: Vec<_> = (0..90).map(|n| format!("e{n}")).collect();
    let main = format!(
        "{WRAP}namespace legacy {{ enum class E {{ {} }}; int go() {{ return 3; }} }}\n\
         WRAP(namespace legacy {{ using enum E; }})\n\
         int main() {{ return legacy::go() - 3 + int(legacy::e0); }}\n",
        names.join(", ")
    );
    let run = migrate("wp571-shadows", &main, &[], "", LADDERS, None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert!(run.patch.contains("acme::go()"), "{}", run.patch);
    assert!(rows(&run.summary, "refutations").is_empty(), "{:?}", run.summary);
}

/// The split entity is listed before 400 shadows, so it is repaired.
#[test]
fn wp571_a_split_is_listed_before_the_shadows() {
    let names: Vec<_> = (0..400).map(|n| format!("p{n}")).collect();
    let main = format!(
        "{WRAP}WRAP(namespace legacy {{ enum class E {{ {} }}; using enum E; }})\n{OPEN}{BOTH}",
        names.join(", ")
    );
    let run = migrate("wp571-listed", &main, &[("b.cpp", USER)], "", LADDERS, None);
    assert_eq!(run.stop(), "base_verified", "{:?}", run.summary);
    let [("legacy::f()", Some(_))] = run.splits("direct")[..] else { panic!("{:?}", run.summary) };
}

/// The internal functions of `m.cpp` move, those of `b.cpp` have the same
/// keys and stay. Each is a row for the reader of `m.cpp`, and none is
/// evidence. With more than it lists, one could be a split entity.
#[test]
fn wp571_an_unlisted_unit_never_passes() {
    for (n, stop) in [(60, "refusal_free"), (70, "unattributed_split")] {
        let each =
            |text: &str| -> String { (0..n).map(|i| text.replace('#', &i.to_string())).collect() };
        let functions =
            format!("namespace legacy {{ {}}}\n", each("static int f#() { return 0; } "));
        let calls = each("+ legacy::f#() ");
        let main = format!("{functions}int main() {{ return 0 {calls}; }}\n");
        let other = format!("#include \"dep/d.h\"\n{functions}int g() {{ return DEP(); }}\n");
        let header = format!("#define DEP() 0 {calls}\n");
        let extra = [("b.cpp", other.as_str()), ("dep/d.h", header.as_str())];
        let run = migrate(&format!("wp571-unlisted-{n}"), &main, &extra, "", LADDERS, None);
        assert_eq!(run.stop(), stop, "{:?}", run.summary);
        assert_eq!(run.patch.is_empty(), n == 70, "{}", run.patch);
        let issues = rows(&run.summary, "refutations");
        if n == 60 {
            assert!(issues.is_empty(), "{:?}", run.summary);
            continue;
        }
        let [row] = issues else { panic!("{:?}", run.summary) };
        assert_eq!((get_str(row, "why"), get_u64(row, "omitted")), (Some("unlisted"), Some(6)));
        assert_eq!(get_field(row, "pin"), Some(&Value::Null));
    }
}

/// A run with one judge round. It pins the splits that are listed, and the
/// terminal check, which chooses nothing, finds the rest.
#[test]
fn wp571_a_split_at_the_terminal_check_is_unresolved() {
    let root = test_root("wp571-terminal");
    let mut main = String::new();
    for i in 0..70 {
        writeln!(
            main,
            "#define B{i}(N) namespace legacy {{ void g{i}(); }} namespace N {{ void g{i}() {{}} }}\nB{i}(legacy)"
        )
        .unwrap();
    }
    main += "int main() { legacy::g0(); }\n";
    let summary = run_configured(&root, "1", &main, "", &[], LADDERS, |_| {});
    assert_eq!(get_str(&summary, "stop_reason"), Some("unresolved_split"), "{summary:?}");
    assert_eq!(rows(&summary, "refutations").len(), 70, "{summary:?}");
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "");
}
