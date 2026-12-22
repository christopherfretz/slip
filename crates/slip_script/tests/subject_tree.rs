//! The written tree (`spec/api.md` §6.9; `docs/wp/WP-595.md`):
//! `KilnSubject`'s answers over whole programs, calling the trait
//! directly.
//!
//! Each program of `tests/tree/` has its tree beside it (`<name>.tree`):
//! a line per node, indented by its parent, with its part, its syntax and
//! the exact bytes of its extent (`-` for a node without one).
//! `SLIP_BLESS=1` writes them; a change is reviewed like code. The same
//! programs pass [`audit`], which holds what is true of every tree.

mod common;

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_script::kiln_subject::KilnSubject;
use slip_script::subject::{Range, Subject, Value};
use slip_script::syntax::{Part, Syntax};

fn with<R>(files: &[(&str, &str)], f: impl FnOnce(&KilnSubject<'_>) -> R) -> R {
    let snippet = Snippet { files, main: files[0].0, include: &[], std: "c++23" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let owned = |_: &[u8]| true;
        f(&KilnSubject::from_snippet(p, &owned).expect("a unit with tables"))
    })
    .expect("the snippet parses")
}

fn range(s: &KilnSubject<'_>, v: Value) -> Option<Range> {
    s.extent(v).expect("a node has an extent or null")
}

fn text(s: &KilnSubject<'_>, v: Value) -> Option<String> {
    range(s, v).map(|r| String::from_utf8(s.text(r).to_vec()).expect("UTF-8"))
}

/// Every node, by syntax.
fn all(s: &KilnSubject<'_>) -> Vec<Value> {
    Syntax::ALL.iter().flat_map(|&x| s.nodes(x, None)).collect()
}

/// The nodes without a parent, in source order.
fn roots(s: &KilnSubject<'_>) -> Vec<Value> {
    let mut roots: Vec<(Option<Range>, Value)> = all(s)
        .into_iter()
        .filter(|&v| s.parent_node(v).is_none())
        .map(|v| (range(s, v), v))
        .collect();
    roots.sort_by_key(|&(r, _)| r.map(|r| (r.file, r.lo)));
    roots.into_iter().map(|(_, v)| v).collect()
}

fn render(s: &KilnSubject<'_>) -> String {
    let mut out = String::new();
    let mut stack: Vec<(usize, Value)> = roots(s).into_iter().rev().map(|v| (0, v)).collect();
    while let Some((depth, v)) = stack.pop() {
        let part = match s.part(v) {
            Part::None => String::new(),
            p => format!("{}: ", p.name()),
        };
        let text = text(s, v).map_or("-".to_owned(), |t| t.replace('\n', "\\n"));
        writeln!(out, "{}{part}{} {text}", "  ".repeat(depth), s.syntax(v).name()).unwrap();
        stack.extend(s.children(v, None).into_iter().rev().map(|c| (depth + 1, c)));
    }
    out
}

/// What is true of the tree of every unit (§6.9).
fn audit(s: &KilnSubject<'_>, what: &str) {
    let nodes = all(s);
    let census = s.tree_census();
    // Rule 5: each node once, over the values of `syntax`.
    assert_eq!(nodes.iter().collect::<HashSet<_>>().len(), nodes.len(), "{what}: once");
    assert_eq!(nodes.len(), census.nodes, "{what}: all");
    assert_eq!(s.nodes(Syntax::None, None), [], "{what}: none");
    let place: HashMap<Value, usize> = nodes.iter().zip(0..).map(|(&v, i)| (v, i)).collect();
    let mut found = 0;
    for &v in &nodes {
        let at = || format!("{what}: {} {:?} {:?}", s.syntax(v).name(), v, text(s, v));
        assert!(s.is_live(v), "{}: live", at());
        assert_ne!(s.syntax(v), Syntax::None, "{}", at());
        let _ = (s.display(v), s.place(v), s.kind_bits(v), s.identifier(v));
        let children = s.children(v, None);
        found += children.len();
        let mut parts: HashMap<Part, Vec<Value>> = HashMap::new();
        for &c in &children {
            // Rule 4: one parent, one part, and the two agree.
            assert!(place.contains_key(&c), "{}: a child is a node", at());
            assert_eq!(s.parent_node(c), Some(v), "{}: {:?}", at(), text(s, c));
            assert_ne!(s.part(c), Part::None, "{}", at());
            parts.entry(s.part(c)).or_default().push(c);
        }
        for &p in Part::ALL {
            let these = parts.remove(&p).unwrap_or_default();
            assert_eq!(s.children(v, Some(p)), these, "{}: {}", at(), p.name());
            assert!(p.is_list() || these.len() <= 1, "{}: one {}", at(), p.name());
            assert_eq!(s.child(v, p), these.first().copied(), "{}: {}", at(), p.name());
        }
        // Rule 6: what has an extent lies inside its parent's and after
        // the sibling before it; an attribute may stand anywhere.
        let mut before: Option<(Range, Value)> = None;
        for &c in children.iter().filter(|&&c| s.syntax(c) != Syntax::Attribute) {
            let Some(r) = range(s, c) else { continue };
            assert!(s.tiers(r).is_some(), "{}: a range the unit gives", at());
            if let Some(p) = range(s, v) {
                assert!(
                    p.file == r.file && p.lo <= r.lo && r.hi <= p.hi,
                    "{}: holds {:?}",
                    at(),
                    text(s, c)
                );
            }
            // Arguments of one invocation: used twice, or in another order.
            let in_argument = |r| s.tiers(r).is_some_and(|t| t[1]);
            if let Some((b, x)) =
                before.filter(|(b, _)| b.file == r.file && !(in_argument(*b) && in_argument(r)))
            {
                assert!(b.hi <= r.lo, "{}: {:?} before {:?}", at(), text(s, x), text(s, c));
            }
            before = Some((r, c));
        }
        // Rule 1: what `arguments_as_written` gives are the same nodes.
        if let (Syntax::Call | Syntax::Construction, Value::Expression(e)) = (s.syntax(v), v) {
            for a in s.arguments(e).unwrap_or_default() {
                let a = Value::Expression(a);
                assert_eq!(s.parent_node(a), Some(v), "{}: {:?}", at(), text(s, a));
            }
        }
        // `nodes_of(s, v)`: `v` and what is below it.
        if children.len() > 1 {
            let below: usize = Syntax::ALL.iter().map(|&x| s.nodes(x, Some(v)).len()).sum();
            let mut expected = 0;
            let mut stack = vec![v];
            while let Some(v) = stack.pop() {
                expected += 1;
                stack.extend(s.children(v, None));
            }
            assert_eq!(below, expected, "{}: within", at());
        }
    }
    assert_eq!(found + roots(s).len(), nodes.len(), "{what}: every node is a child or a root");
    assert_eq!(s.trees_built(), 1, "{what}: one tree");
    assert_eq!(census.repeated, 0, "{what}: the walk reaches each node once");
}

/// The programs of `tests/tree/`: each passes the audit, and its tree is
/// the one written beside it.
#[test]
fn s6_9_the_trees_of_the_programs() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tree");
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| Path::new(n).extension().is_some_and(|x| x == "cpp"))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    let (h, inc) = (read("macros.h"), read("twice.inc"));
    let mut wrong = Vec::new();
    for name in &names {
        let source = read(name);
        let files = [(name.as_str(), &*source), ("macros.h", &*h), ("twice.inc", &*inc)];
        let tree = with(&files, |s| {
            audit(s, name);
            render(s)
        });
        let file = dir.join(name).with_extension("tree");
        if std::env::var_os("SLIP_BLESS").is_some() {
            std::fs::write(&file, &tree).unwrap();
        } else if std::fs::read_to_string(&file).ok().as_deref() != Some(&*tree) {
            wrong.push(format!("{name}:\n{tree}"));
        }
    }
    assert!(wrong.is_empty(), "the tree differs from its file:\n{}", wrong.join("\n"));
}

/// §6.9 rule 6: a header two units read has in both the same nodes, with
/// the same parts and bytes, whatever stands before it.
#[test]
fn s6_9_a_header_read_by_two_units() {
    let header = "#define TWICE(x) x + x\ntemplate <class T> struct S { T m = 1; };\n\
                  inline int f(int a) { return TWICE(a * 2) + S<int>{}.m; }\n";
    let nodes = |main: &str| {
        with(&[("main.cpp", main), ("h.h", header)], |s| {
            audit(s, main);
            let mut at_top = String::new();
            for v in roots(s) {
                let Some(r) = range(s, v).filter(|&r| s.text(r) != b"int x;") else { continue };
                assert!(header.as_bytes()[r.lo as usize..].starts_with(s.text(r)), "in the header");
                let mut stack = vec![v];
                while let Some(v) = stack.pop() {
                    let r = range(s, v).map(|r| (r.lo, r.hi));
                    writeln!(at_top, "{:?} {:?} {r:?}", s.part(v), s.syntax(v)).unwrap();
                    stack.extend(s.children(v, None));
                }
            }
            at_top
        })
    };
    let one = nodes("#include \"h.h\"\n");
    assert!(one.lines().count() > 15, "{one}");
    assert_eq!(one, nodes("int x;\n#define M\n#include \"h.h\"\n"));
}
