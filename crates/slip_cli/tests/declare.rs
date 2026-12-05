//! Declared changes by name (`spec/verify.md` §2.3, "Tests"): the text,
//! what it needs, names resolved in hand-written records (every error, its
//! line, the order of errors), and, over parsed snippets, the loop the
//! command runs: records of both images, `resolve`, the post-image's
//! records under the rules, `finish`, then the post-image digested under
//! the declared rules and compared with the pre-image under the declared
//! exemptions, which finds nothing (where without them it finds the
//! change).
//!
//! The question this file answers for the trusted base: a name resolves to
//! the key the author meant or to an error, never to another key: a name
//! two keys have is `Ambiguous`, a missing one `NoUnit`, a fallback key
//! `Fallback`, and a rule is what verification then checks.

use slip_cli::declare::{
    Entity, ErrorKind, Line, LineError, Needs, Resolved, check_covered, finish, finish_bound,
    needs, read, resolve, resolve_with, uncovered, with_placed_hint,
};
use slip_digest::records::{Facts, Record, facts, records};
use slip_digest::{Detail, Input, Options, Output};
use slip_model::Digest;
use slip_model::declared::{Declared, ExistingLocal};
use slip_model::digests::{Group, GroupClass};
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::FindingKind;
use slip_verify::{Exemptions, compare_groups};

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

fn ent(kind: Option<KeyKind>, text: &str) -> Entity {
    Entity { kind, text: text.to_owned() }
}

// ---------------------------------------------------------------------------
// The text

// §2.3 "Format": every line form, comments, blank lines, a kind, `=`, the
// global namespace, CRLF ends of line, blanks around the parts.
#[test]
fn read_every_line_form() {
    let text = "# a comment\n\n  \t\nrelocate acme::inner => :: inner\r\nrelocate [function] n::f(int) => n :: g\n\
                relocate C::m(int) =>  D::=\nchanged a\ncreated  [class]  ns::T<int>\nremoved b::c()\n   # indented comment\n";
    let lines = read(text).unwrap();
    let want = vec![
        (
            4,
            Line::Relocate {
                entity: ent(None, "acme::inner"),
                parent: None,
                name: Some("inner".into()),
            },
        ),
        (
            5,
            Line::Relocate {
                entity: ent(Some(KeyKind::Function), "n::f(int)"),
                parent: Some(ent(None, "n")),
                name: Some("g".into()),
            },
        ),
        (
            6,
            Line::Relocate {
                entity: ent(None, "C::m(int)"),
                parent: Some(ent(None, "D")),
                name: None,
            },
        ),
        (7, Line::Changed(ent(None, "a"))),
        (8, Line::Created(ent(Some(KeyKind::Class), "ns::T<int>"))),
        (9, Line::Removed(ent(None, "b::c()"))),
    ];
    assert_eq!(lines, want);
    // WP-111: `kept`.
    assert_eq!(
        read("kept  [class] a::B ").unwrap(),
        [(1, Line::Kept(ent(Some(KeyKind::Class), "a::B")))]
    );
    assert_eq!(read("kept").unwrap_err().kind, ErrorKind::Syntax);
    assert_eq!(read("placed a::B").unwrap(), [(1, Line::Placed(ent(None, "a::B")))]);
    assert_eq!(read("placed").unwrap_err().kind, ErrorKind::Syntax);
    assert_eq!(
        read("kept @0123456789abcdef").unwrap(),
        [(1, Line::Kept(ent(None, "@0123456789abcdef")))]
    );
    // WP-144: `existing`.
    assert_eq!(
        read("existing  [function] acme::x(int) ").unwrap(),
        [(1, Line::Existing(ent(Some(KeyKind::Function), "acme::x(int)")))]
    );
    assert_eq!(
        read("existing acme::newlib").unwrap(),
        [(1, Line::Existing(ent(None, "acme::newlib")))]
    );
    assert_eq!(read("existing").unwrap_err().kind, ErrorKind::Syntax);
    assert_eq!(read("existing   ").unwrap_err().kind, ErrorKind::Syntax);
    assert_eq!(read("").unwrap(), vec![]);
    // A parent with `::` in it: the name is after the last one.
    let l = read("relocate x => a::b :: y").unwrap();
    assert_eq!(
        l[0].1,
        Line::Relocate {
            entity: ent(None, "x"),
            parent: Some(ent(None, "a::b")),
            name: Some("y".into())
        }
    );
    // Every kind's name is accepted.
    for k in KeyKind::ALL {
        let l = read(&format!("changed [{}] x", k.name())).unwrap();
        assert_eq!(l[0].1, Line::Changed(ent(Some(k), "x")));
    }
}

// §2.3: every `Syntax` error, with its line; the first one is returned.
#[test]
fn read_syntax_errors() {
    let bad = [
        "rename x",
        "changed",
        "changed   ",
        "relocate",
        "relocate x",
        "relocate x => y",
        "relocate x => :: 1a",
        "relocate x => :: a b",
        "relocate x => :: ",
        "relocate  => :: a",
        "changed [nosuchkind] x",
        "changed [class x",
        "changed [class]",
        "relocate x => [nosuchkind] y :: z",
        "changedx",
    ];
    for b in bad {
        let e = read(&format!("# ok\nchanged a\n{b}\nremoved [nosuchkind] z\n")).unwrap_err();
        assert_eq!((e.line, e.kind), (3, ErrorKind::Syntax), "{b}: {e}");
        assert!(!e.detail.is_empty());
    }
}

// §2.3 the table of parses: `post` for a relocate with a parent, `post_mapped`
// for a `created` line.
#[test]
fn what_lines_need() {
    let n = |t: &str| needs(&read(t).unwrap());
    assert_eq!(n(""), Needs { post: false, post_mapped: false });
    assert_eq!(
        n("relocate a => :: b\nchanged c\nremoved d"),
        Needs { post: false, post_mapped: false }
    );
    assert_eq!(n("relocate a => x :: b"), Needs { post: true, post_mapped: false });
    assert_eq!(n("created a"), Needs { post: false, post_mapped: true });
    assert_eq!(n("created a\nrelocate a => x :: ="), Needs { post: true, post_mapped: true });
    // WP-220 fix round 2: `kept` resolves in the pre-images, `placed` in the
    // post-images under the rules.
    assert_eq!(n("kept a"), Needs { post: false, post_mapped: false });
    assert_eq!(n("placed a"), Needs { post: false, post_mapped: true });
    assert_eq!(n("existing a"), Needs { post: false, post_mapped: false });
}

// ---------------------------------------------------------------------------
// Resolution in hand-written records

fn rec(key: &Key, name: &str) -> Record {
    Record {
        id: key.id(),
        key: Some(key.clone()),
        kind: key.kind,
        class: GroupClass::Declared,
        name: name.to_owned(),
        indeterminate: false,
        local: false,
        files: Vec::new(),
        tu_local: false,
        unit_id: Some(key.id()),
        unit_file: None,
        designator: None,
    }
}

fn sorted(mut v: Vec<Record>) -> Vec<Record> {
    v.sort_by(|a, b| (a.id, &a.name).cmp(&(b.id, &b.name)));
    v
}

fn key(kind: KeyKind, parent: Parent, name: Name, disc: Option<Digest>) -> Key {
    Key { kind, parent, name, disc }
}

/// A pre-image: namespaces `n` and `m`, `n::f(int)` (a function and,
/// with the same name, a variable template of another key, as a stand-in
/// for two entities of one name), `n::f(char)`, `n::C` with an operator,
/// a fallback key, and `<order>`.
struct Pre {
    recs: Vec<Record>,
    n: Key,
    f_int: Key,
    f_char: Key,
    c: Key,
}

fn pre() -> Pre {
    let n = key(KeyKind::Namespace, Parent::Root, ident("n"), None);
    let m = key(KeyKind::Namespace, Parent::Root, ident("m"), None);
    let f_int = key(KeyKind::Function, Parent::Unit(n.id()), ident("f"), Some(Digest([1; 32])));
    let f_int_v = key(KeyKind::VariableTemplate, Parent::Unit(n.id()), ident("f"), None);
    let f_char = key(KeyKind::Function, Parent::Unit(n.id()), ident("f"), Some(Digest([2; 32])));
    let c = key(KeyKind::Class, Parent::Unit(n.id()), ident("C"), None);
    let op = key(KeyKind::Function, Parent::Unit(c.id()), Name::Operator(7), Some(Digest([3; 32])));
    let order = key(KeyKind::Order, Parent::Root, Name::Order, None);
    let fallback = Record {
        id: Digest([9; 32]),
        key: None,
        kind: KeyKind::Friend,
        class: GroupClass::Declared,
        name: "n::C::<friend>".into(),
        indeterminate: true,
        local: false,
        files: Vec::new(),
        tu_local: false,
        unit_id: Some(Digest([9; 32])),
        unit_file: None,
        designator: None,
    };
    let recs = sorted(vec![
        rec(&n, "n"),
        rec(&m, "m"),
        rec(&f_int, "n::f(int)"),
        rec(&f_int_v, "n::f(int)"),
        rec(&f_char, "n::f(char)"),
        rec(&c, "n::C"),
        rec(&op, "n::C::operator+(n::C)"),
        rec(&order, "<order>"),
        fallback,
    ]);
    Pre { recs, n, f_int, f_char, c }
}

fn err(text: &str, pre: &[Record], post: &[Record]) -> LineError {
    resolve(&read(text).unwrap(), pre, post).unwrap_err()
}

// §2.3: a relocate to the global namespace, with a new name and with `=`;
// the rule matches the new place and gives back the key.
#[test]
fn relocate_to_the_global_namespace() {
    let p = pre();
    let r = resolve(
        &read("relocate n::C => :: D\nrelocate [function] n::f(char) => :: =").unwrap(),
        &p.recs,
        &[],
    )
    .unwrap();
    let want = vec![
        Rule {
            parent: Parent::Root,
            kind: KeyKind::Class,
            name: ident("D"),
            disc: None,
            to_parent: p.c.parent,
            to_name: p.c.name.clone(),
        },
        Rule {
            parent: Parent::Root,
            kind: KeyKind::Function,
            name: ident("f"),
            disc: p.f_char.disc,
            to_parent: Parent::Unit(p.n.id()),
            to_name: ident("f"),
        },
    ];
    assert_eq!(r.rules, RuleTable::new(want).unwrap());
    assert!(r.changed.is_empty() && r.removed.is_empty());
    // The rule gives back the key: the new place, mapped, is the old key.
    let moved = key(KeyKind::Class, Parent::Root, ident("D"), None);
    assert_eq!(r.rules.map(moved), p.c);
}

// §2.3 `m(P')`: a parent in the post-image, mapped by the rules of the lines
// above: `n` relocated to `fresh`, then `n::C` into `fresh`: the rule's
// parent is `n`'s key (what `fresh` maps to), so the post-image's
// `fresh::C` maps to `n::C`.
#[test]
fn a_parent_mapped_by_the_lines_above() {
    let p = pre();
    let fresh = key(KeyKind::Namespace, Parent::Root, ident("fresh"), None);
    let post = sorted(vec![rec(&fresh, "fresh")]);
    // `n::C => fresh :: =` after the first line would change no key (it
    // moves with `n`): an identity rule, refused (WP-111 review F1); so the
    // class is renamed too.
    let r = resolve(
        &read("relocate n => :: fresh\nrelocate n::C => fresh :: D").unwrap(),
        &p.recs,
        &post,
    )
    .unwrap();
    let rules = r.rules.rules();
    assert_eq!(rules.len(), 2);
    let second = rules.iter().find(|x| x.kind == KeyKind::Class).unwrap();
    assert_eq!(second.parent, Parent::Unit(p.n.id()), "the parent mapped: fresh is n");
    // `fresh::D` of the post-image, its parent mapped first, is `n::C`.
    let fresh_mapped = r.rules.map(fresh.clone());
    assert_eq!(fresh_mapped, p.n);
    let c_post = key(KeyKind::Class, Parent::Unit(fresh_mapped.id()), ident("D"), None);
    assert_eq!(r.rules.map(c_post), p.c);
    // WP-111: the other order is refused (`Order`), at the later line,
    // naming the earlier: the first line's parent would not be mapped and
    // its rule would match nothing.
    let e = err("relocate n::C => fresh :: D\nrelocate n => :: fresh", &p.recs, &post);
    assert_eq!((e.line, e.kind), (2, ErrorKind::Order), "{e}");
    assert_eq!(
        e.detail,
        "the rule of `n` relocates `fresh`, or a namespace or class around it, which line 1 \
         resolved as a new parent without it: this line must come before line 1"
    );
}

// `m` up a chain: a parent whose own parent is relocated, two levels up;
// and a parent whose parent's record is missing is kept as it is.
#[test]
fn a_parent_mapped_up_its_chain() {
    let p = pre();
    let top = key(KeyKind::Namespace, Parent::Root, ident("top"), None);
    let mid = key(KeyKind::Namespace, Parent::Unit(top.id()), ident("mid"), None);
    let post = sorted(vec![rec(&top, "top"), rec(&mid, "top::mid")]);
    let r = resolve(
        &read("relocate m => :: top\nrelocate n::C => top::mid :: =").unwrap(),
        &p.recs,
        &post,
    )
    .unwrap();
    let c_rule = r.rules.rules().iter().find(|x| x.kind == KeyKind::Class).unwrap();
    let m = key(KeyKind::Namespace, Parent::Root, ident("m"), None);
    let mid_mapped = key(KeyKind::Namespace, Parent::Unit(m.id()), ident("mid"), None);
    assert_eq!(c_rule.parent, Parent::Unit(mid_mapped.id()));
    // `top` missing from the post records: `mid` is kept unmapped.
    let post = sorted(vec![rec(&mid, "top::mid")]);
    let r = resolve(
        &read("relocate m => :: top\nrelocate n::C => top::mid :: =").unwrap(),
        &p.recs,
        &post,
    )
    .unwrap();
    let c_rule = r.rules.rules().iter().find(|x| x.kind == KeyKind::Class).unwrap();
    assert_eq!(c_rule.parent, Parent::Unit(mid.id()));
}

// §2.3 `changed`, `removed` resolve in the pre-image; the lists are sorted.
#[test]
fn exemptions_resolve_in_the_pre_image() {
    let p = pre();
    let r = resolve(
        &read("changed n::C\nchanged [function] n::f(char)\nremoved n::C\ncreated nothing")
            .unwrap(),
        &p.recs,
        &[],
    )
    .unwrap();
    let mut changed = vec![p.c.id(), p.f_char.id()];
    changed.sort_unstable();
    assert_eq!(
        r,
        Resolved {
            rules: RuleTable::empty(),
            changed,
            removed: vec![p.c.id()],
            existing: vec![],
            existing_local: vec![],
            existing_openings: vec![],
            enumerate: false,
            members: vec![],
            unlisted: vec![],
            unwritten: vec![],
            kept: vec![],
            stayers: vec![],
            bound: r.bound.clone(),
        }
    );
    assert_eq!(
        r.bound.iter().map(|b| (b.line, b.word)).collect::<Vec<_>>(),
        [(1, "changed"), (2, "changed"), (3, "removed")]
    );
}

// §2.3 `NoUnit`: nothing of that name (or that kind), with the names that
// contain its last component.
#[test]
fn no_unit() {
    let p = pre();
    let e = err("changed n::g(int)", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (1, ErrorKind::NoUnit));
    assert!(e.detail.contains("no unit's name contains `g`"), "{e}");
    let e = err("changed n::f(long)", &p.recs, &[]);
    assert_eq!(e.kind, ErrorKind::NoUnit);
    assert!(e.detail.contains("`n::f(int)`") && e.detail.contains("`n::f(char)`"), "{e}");
    // A kind no unit of that name has.
    let e = err("changed [class] n::f(char)", &p.recs, &[]);
    assert_eq!(e.kind, ErrorKind::NoUnit);
    assert!(e.detail.contains("[class] n::f(char)"), "{e}");
    // The parent of a relocate is looked for in the post-image.
    let e = err("relocate n::C => n :: =", &p.recs, &[]);
    assert_eq!(e.kind, ErrorKind::NoUnit);
    assert!(e.detail.contains("post-images"), "{e}");
    // Names are taken literally, but for the blanks around them.
    assert!(resolve(&read("changed  n::C \t").unwrap(), &p.recs, &[]).is_ok());
    assert_eq!(err("changed n:: C", &p.recs, &[]).kind, ErrorKind::NoUnit);
    // At most eight suggestions.
    let many: Vec<Record> = sorted(
        (0..20)
            .map(|i| {
                let k = key(KeyKind::Variable, Parent::Root, ident(&format!("v{i}")), None);
                rec(&k, &format!("v{i}"))
            })
            .collect(),
    );
    let e = err("changed v", &many, &[]);
    assert_eq!(e.detail.matches("`v").count(), 2 + 8, "the name twice and eight: {e}");
    assert!(e.detail.ends_with('…'));
}

// §2.3 `Ambiguous`: one name, two keys; a kind tells them apart.
#[test]
fn ambiguous_unless_a_kind_tells_apart() {
    let p = pre();
    let e = err("changed n::f(int)", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (1, ErrorKind::Ambiguous));
    assert!(e.detail.contains("function") && e.detail.contains("variable_template"), "{e}");
    let r = resolve(&read("changed [function] n::f(int)").unwrap(), &p.recs, &[]).unwrap();
    assert_eq!(r.changed, vec![p.f_int.id()]);
    // Two records of one key (two names of one unit cannot be: one key with
    // two kinds is a collision, and both are the same key): not ambiguous.
    let k = key(KeyKind::Variable, Parent::Root, ident("x"), None);
    let mut other = rec(&k, "x");
    other.class = GroupClass::Tu;
    let two = sorted(vec![rec(&k, "x"), other]);
    assert_eq!(resolve(&read("changed x").unwrap(), &two, &[]).unwrap().changed, vec![k.id()]);
}

// §2.3 `Fallback`: a unit with a fallback key cannot be named.
#[test]
fn a_fallback_key_cannot_be_named() {
    let p = pre();
    for text in [
        "changed n::C::<friend>",
        "relocate n::C::<friend> => :: =",
        "removed [friend] n::C::<friend>",
    ] {
        let e = err(text, &p.recs, &[]);
        assert_eq!(e.kind, ErrorKind::Fallback, "{text}: {e}");
    }
    // One record of a key with a Key and one without (a collision): still
    // a fallback.
    let k = key(KeyKind::Variable, Parent::Root, ident("x"), None);
    let mut none = rec(&k, "x");
    none.key = None;
    none.class = GroupClass::Tu;
    let e = err("changed x", &sorted(vec![rec(&k, "x"), none]), &[]);
    assert_eq!(e.kind, ErrorKind::Fallback);
}

// §2.3 `NotRenamable`: a new identifier for a name that is not one; `=` is
// accepted.
#[test]
fn not_renamable() {
    let p = pre();
    let e = err("relocate n::C::operator+(n::C) => :: plus", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (1, ErrorKind::NotRenamable));
    let r =
        resolve(&read("relocate n::C::operator+(n::C) => :: =").unwrap(), &p.recs, &[]).unwrap();
    assert_eq!(r.rules.rules()[0].name, Name::Operator(7));
    assert_eq!(r.rules.rules()[0].to_name, Name::Operator(7));
}

// §2.3 `Refused`: a `relocate` line whose rule `Rule::refusal` refuses
// (spec/verify.md §2.1), one per refused kind a `relocate` line can make.
// A namespace rule across the unnamed namespace cannot be made by one: the
// unnamed namespace's name is not an identifier, so renaming it is
// `NotRenamable`, and no identifier names it.
#[test]
fn refused_rules() {
    let w = key(KeyKind::ClassTemplate, Parent::Root, ident("W"), Some(Digest([1; 32])));
    let f = key(KeyKind::Function, Parent::Root, ident("f"), Some(Digest([2; 32])));
    let at = |kind, name| key(kind, Parent::Unit(f.id()), name, None);
    let spec =
        key(KeyKind::Specialisation, Parent::Unit(w.id()), ident("W"), Some(Digest([3; 32])));
    let partial = key(
        KeyKind::PartialSpecialisation,
        Parent::Unit(w.id()),
        ident("W"),
        Some(Digest([4; 32])),
    );
    let recs = sorted(vec![
        rec(&w, "W"),
        rec(&f, "f()"),
        rec(&spec, "W<int>"),
        rec(&partial, "W<T *>"),
        rec(&at(KeyKind::Resolved, Name::Property(1)), "f()::<resolved>"),
        rec(&at(KeyKind::DefaultArgument, Name::Parameter(0)), "f()::<default argument 0>"),
    ]);
    for (text, what) in [
        ("relocate W<int> => :: V", "a rule may not match a specialisation"),
        ("relocate W<T *> => :: =", "a rule may not match a specialisation"),
        ("relocate f()::<resolved> => :: =", "a rule may not match a resolved"),
        ("relocate f()::<default argument 0> => :: =", "a rule may not match a resolved"),
    ] {
        let e = err(&format!("# x\n{text}"), &recs, &[]);
        assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "{text}: {e}");
        assert!(e.detail.contains(what), "{text}: {e}");
    }
    let anon = key(KeyKind::Namespace, Parent::Root, Name::Anonymous, None);
    let recs = sorted(vec![rec(&anon, "(anonymous namespace)")]);
    let e = err("relocate (anonymous namespace) => :: n", &recs, &[]);
    assert_eq!(e.kind, ErrorKind::NotRenamable, "{e}");
    // Relocated to where it is: a rule that changes nothing, refused
    // (WP-111 review, F1).
    let e = err("relocate (anonymous namespace) => :: =", &recs, &[]);
    assert_eq!(e.kind, ErrorKind::Refused, "{e}");
}

// §2.3 `Duplicate`: two relocates whose rules match the same; a key twice
// in one list (at the later line); in two lists is allowed.
#[test]
fn duplicates() {
    let p = pre();
    let e = err("relocate n::C => :: D\n# x\nrelocate n::C => :: D", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (3, ErrorKind::Duplicate));
    // One entity moved twice to one place (two entities: below).
    let e = err(
        "relocate [function] n::f(char) => :: g\nrelocate [function] n::f(char) => :: g",
        &p.recs,
        &[],
    );
    assert_eq!((e.line, e.kind), (2, ErrorKind::Duplicate));
    let e = err("changed n::C\nremoved n::C\nchanged n::C", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (3, ErrorKind::Duplicate));
    let e = err("removed n::C\nremoved n::C", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (2, ErrorKind::Duplicate));
    // The same entity relocated to two places: two rules would produce
    // its key, which no table holds (WP-111 review, F1): the later line is
    // the error, naming the earlier.
    let e = err("relocate n::C => :: D\n\nrelocate n::C => :: E", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (3, ErrorKind::Duplicate), "{e}");
    assert!(e.detail.contains("the rule of line 1 produces"), "{e}");
    // A namespace split in two by two namespace rules, likewise.
    let e = err("relocate n => :: x\nrelocate n => :: y", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (2, ErrorKind::Duplicate), "{e}");
    assert!(e.detail.contains("line 1"), "{e}");
    // A rule that changes nothing is refused (§2.1).
    let e = err("changed n::C\nrelocate n::C => n :: =", &p.recs, &sorted(vec![rec(&p.n, "n")]));
    assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "{e}");
}

// §2.3: the first error in file order, whatever its kind.
#[test]
fn the_first_error_in_file_order() {
    let p = pre();
    let text =
        "changed n::C\nchanged n::f(int)\nchanged nothing\nchanged n::C::<friend>\nchanged n::C\n";
    let e = err(text, &p.recs, &[]);
    assert_eq!((e.line, e.kind), (2, ErrorKind::Ambiguous));
    let text = "changed n::C\nchanged nothing\nchanged n::f(int)\n";
    assert_eq!(err(text, &p.recs, &[]).line, 2);
    // `created` lines are not looked at by resolve.
    assert!(resolve(&read("created nothing\nchanged n::C").unwrap(), &p.recs, &[]).is_ok());
    // A `Display` with the line.
    assert!(err("changed nothing", &p.recs, &[]).to_string().starts_with("line 1: no unit: "));
}

// §2.3 `created` resolves in `post_mapped` (the post-image under the
// rules), in `finish`; the `Declared` has every list sorted.
#[test]
fn finish_resolves_created_in_the_mapped_post_image() {
    let p = pre();
    let lines =
        read("relocate n::C => :: D\nchanged n::C\ncreated D::fresh\ncreated D::other\n").unwrap();
    let r = resolve(&lines, &p.recs, &[]).unwrap();
    let rules = r.rules.clone();
    let fresh = key(KeyKind::Variable, Parent::Unit(p.c.id()), ident("fresh"), None);
    let other = key(KeyKind::Variable, Parent::Unit(p.c.id()), ident("other"), None);
    let mapped = sorted(vec![rec(&fresh, "D::fresh"), rec(&other, "D::other")]);
    let d = finish(&lines, r.clone(), &mapped).unwrap();
    let mut created = vec![fresh.id(), other.id()];
    created.sort_unstable();
    assert_eq!(d, Declared::new(rules.rules().to_vec(), vec![p.c.id()], created, vec![]).unwrap());
    // Its errors, at their lines.
    let e = finish(&lines, r.clone(), &mapped[..1]).unwrap_err();
    assert_eq!(e.kind, ErrorKind::NoUnit);
    assert_eq!(e.line, if mapped[0].name == "D::fresh" { 4 } else { 3 });
    let twice = read("created D::fresh\ncreated D::fresh").unwrap();
    assert_eq!(finish(&twice, r, &mapped).unwrap_err().line, 2);
}

// WP-220 fix round 2 (design §1.1, §2.2): a `kept` line names a
// pre-image entity, resolved in the pre-images with no rules, into
// `Declared.kept`, sorted; a name no pre-image unit has is `NoUnit` even
// when a post-image unit has it (no fall-through between images), and a
// second line for one key `Duplicate`, at its line.
#[test]
fn s2_3_kept_resolves_in_the_pre_images() {
    let p = pre();
    let lines = read("relocate n => :: fresh\nkept n::f(char)\nkept n::C\n").unwrap();
    let r = resolve(&lines, &p.recs, &[]).unwrap();
    let mut want = vec![p.f_char.id(), p.c.id()];
    want.sort_unstable();
    assert_eq!(r.kept, want);
    // Nothing of the post-images is read: a post-image unit of the name
    // does not bind it.
    let other = key(KeyKind::Class, Parent::Unit(p.n.id()), ident("Other"), None);
    let d = finish(&lines, r.clone(), &[rec(&other, "n::C")]).unwrap();
    assert_eq!(d.kept(), want);
    let e = err("relocate n => :: fresh\nkept n::f(char)\nkept nothing", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (3, ErrorKind::NoUnit), "{e}");
    assert!(e.detail.contains("no unit of the pre-images is named `nothing`"), "{e}");
    let e = err("relocate n => :: fresh\nkept n::C\n\nkept n::C", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (4, ErrorKind::Duplicate), "{e}");
    assert_eq!(e.detail, "a second `kept` line for `n::C`");
    // The bound lines (§8.8's output), in file order.
    let (_, bound) = finish_bound(&lines, r, &[]).unwrap();
    let short = |k: &Key| k.id().to_string()[..16].to_owned();
    assert_eq!(
        bound.iter().map(ToString::to_string).collect::<Vec<_>>(),
        [
            format!("kept {} [function] n::f(char) pre", short(&p.f_char)),
            format!("kept {} [class] n::C pre", short(&p.c)),
        ]
    );
}

// WP-220 fix round 2 (design §2.3, re-check b V1 and V2, MF3 m7): one test
// per refusal of a `kept` line, each at its line, and the kind-less and
// kinded names that bind nothing or two keys.
#[test]
fn wp220_kept_refusals() {
    let p = pre();
    let refused = |text: &str, recs: &[Record], line: u64, has: &str| {
        let e = err(text, recs, &[]);
        assert_eq!((e.line, e.kind), (line, ErrorKind::Refused), "{text}: {e}");
        assert!(e.detail.contains(has), "{text}: {e}");
    };
    // Not fit: a namespace (K), a class member, C language linkage, a
    // builtin, a parent with no record (fail closed).
    refused("relocate n => :: fresh\nkept m", &p.recs, 2, "a namespace is not kept");
    refused(
        "relocate n => :: fresh\nkept n::C::operator+(n::C)",
        &p.recs,
        2,
        "it follows its class or template",
    );
    let cf = key(KeyKind::Function, Parent::CLinkage, ident("cf"), Some(Digest([4; 32])));
    let bi = key(KeyKind::Function, Parent::Builtin, ident("bf"), Some(Digest([5; 32])));
    let orphan = key(KeyKind::Variable, Parent::Unit(Digest([6; 32])), ident("o"), None);
    let mut recs = p.recs.clone();
    recs.extend([rec(&cf, "cf()"), rec(&bi, "bf()"), rec(&orphan, "x::o")]);
    let recs = sorted(recs);
    refused("relocate n => :: fresh\nkept cf()", &recs, 2, "C language linkage");
    refused("relocate n => :: fresh\nkept bf()", &recs, 2, "a builtin is not kept");
    refused("relocate n => :: fresh\nkept x::o", &recs, 2, "the record of its parent is missing");
    // `kept` and `removed` give one key (D, D2), whichever comes first.
    refused(
        "relocate n => :: fresh\nremoved n::C\nkept n::C",
        &p.recs,
        3,
        "both `kept` and `removed`",
    );
    refused(
        "relocate n => :: fresh\nkept n::C\nremoved n::C",
        &p.recs,
        2,
        "both `kept` and `removed`",
    );
    // A rule of the file produces the key (E2; also a namespace's rule).
    refused("relocate n::C => :: D\nkept n::C", &p.recs, 2, "the key rule 0 produces");
    refused("kept n::f(char)\nrelocate n::f(char) => :: g", &p.recs, 1, "the key rule 0 produces");
    // `kept` with no rule: nothing could move it, nothing proves it.
    refused("kept n::C", &p.recs, 1, "`kept` without a rule");
    // m7: a kind no pre-image unit of the name has is `NoUnit`; the
    // kind-less name of two keys is `Ambiguous`; the kind tells them apart.
    let e = err("relocate n => :: fresh\nkept [class] n::f(char)", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (2, ErrorKind::NoUnit), "{e}");
    let e = err("relocate n => :: fresh\nkept n::f(int)", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (2, ErrorKind::Ambiguous), "{e}");
    let r =
        resolve(&read("relocate n => :: fresh\nkept [function] n::f(int)").unwrap(), &p.recs, &[])
            .unwrap();
    assert_eq!(r.kept, [p.f_int.id()]);
    // A fallback key cannot be named.
    let e = err("relocate n => :: fresh\nkept n::C::<friend>", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (2, ErrorKind::Fallback), "{e}");
    // A typo that a post-image unit is named by: the message says `placed`.
    let lines = read("relocate n => :: fresh\nkept fresh::add").unwrap();
    let e = resolve(&lines, &p.recs, &[]).unwrap_err();
    let add = key(KeyKind::Variable, Parent::Unit(p.n.id()), ident("add"), None);
    let hinted = with_placed_hint(e.clone(), &lines, &[rec(&add, "fresh::add")]);
    assert_eq!((hinted.line, hinted.kind), (2, ErrorKind::NoUnit));
    assert!(hinted.detail.ends_with("write `placed` if the edit adds it"), "{hinted}");
    assert_eq!(with_placed_hint(e.clone(), &lines, &[]), e);
}

// WP-220 fix round 2 (design §2.1): `@<hex>` names the one key of the
// line's image set that starts with it: none is `NoUnit`, two `Ambiguous`;
// a kind or a malformed key is `Syntax`.
#[test]
fn wp220_entity_by_key_prefix() {
    let fx = pre();
    let hex = |k: &Key, n: usize| k.id().to_string()[..n].to_owned();
    let r = resolve(
        &read(&format!("relocate n => :: fresh\nkept @{}", hex(&fx.c, 16))).unwrap(),
        &fx.recs,
        &[],
    )
    .unwrap();
    assert_eq!(r.kept, [fx.c.id()]);
    let r =
        resolve(&read(&format!("changed @{}", hex(&fx.c, 64))).unwrap(), &fx.recs, &[]).unwrap();
    assert_eq!(r.changed, [fx.c.id()]);
    // Two records whose keys share 16 hex digits.
    let mut rec_a = rec(&key(KeyKind::Variable, Parent::Root, ident("a"), None), "a");
    let mut rec_b = rec(&key(KeyKind::Variable, Parent::Root, ident("b"), None), "b");
    rec_a.id = Digest([0xab; 32]);
    rec_a.unit_id = Some(rec_a.id);
    let mut bid = [0xab; 32];
    bid[31] = 0xcd;
    rec_b.id = Digest(bid);
    rec_b.unit_id = Some(rec_b.id);
    let mut recs = fx.recs.clone();
    recs.extend([rec_a, rec_b]);
    let recs = sorted(recs);
    let got = err("changed @abababababababab", &recs, &[]);
    assert_eq!((got.line, got.kind), (1, ErrorKind::Ambiguous), "{got}");
    let r = resolve(&read(&format!("changed @{}", "ab".repeat(32))).unwrap(), &recs, &[]).unwrap();
    assert_eq!(r.changed, [Digest([0xab; 32])]);
    let none = (0u8..=255)
        .map(|x| format!("{x:02x}").repeat(8))
        .find(|h| !recs.iter().any(|r| r.id.to_string().starts_with(h)))
        .unwrap();
    let got = err(&format!("changed @{none}"), &recs, &[]);
    assert_eq!((got.line, got.kind), (1, ErrorKind::NoUnit), "{got}");
    for bad in [
        "kept @abc",
        "kept [class] @abababababababab",
        "kept @ABABABABABABABAB",
        &format!("kept @{}", "a".repeat(65)),
    ] {
        assert_eq!(read(bad).unwrap_err().kind, ErrorKind::Syntax, "{bad}");
    }
}

// P-b (design 224r §2; bug class: a declare target bound by matching printed
// names, or by a raw `KeyId`, instead of by the unit id): `@<hex>` resolves among
// unit ids through `unit_ref::resolve`, the fold's resolver. A TU-local record
// answers to its unit id, `local_unit_key(KeyId, file)` (`Record::unit_id`), and the line
// carries its `KeyId`; its raw `KeyId` names nothing (`no unit`, with a hint that
// lists its unit ids and files); a prefix two unit ids share is `ambiguous`,
// listing both in full, and never takes the first.
#[test]
fn declare_key_is_unit_id_prefix() {
    use slip_model::migrate::local_unit_key;
    let fx = pre();
    let local = key(KeyKind::Function, Parent::Unit(fx.n.id()), ident("helper"), None);
    // Two TUs, each declaring its own `helper` first in its own file: a record each, with
    // the unit id `slip_digest` gives (`Record::unit_id`, the fold's).
    let (ua, ub) =
        (local_unit_key(&local.id(), b"/s/a.cpp"), local_unit_key(&local.id(), b"/s/b.cpp"));
    let mut recs = fx.recs.clone();
    for (f, u) in [(&b"/s/a.cpp"[..], ua), (&b"/s/b.cpp"[..], ub)] {
        let mut tu = rec(&local, "n::helper()");
        tu.local = true;
        tu.tu_local = true;
        tu.files = vec![f.to_vec()];
        tu.unit_id = Some(u);
        tu.unit_file = Some(f.to_vec());
        recs.push(tu);
    }
    let recs = sorted(recs);
    let text = |kw: &str, id: &Digest, n: usize| format!("{kw} @{}", &id.to_string()[..n]);
    // By either unit id (16 digits or all 64), the line binds the record: its `KeyId`.
    for (id, n) in [(ua, 16), (ub, 64), (ub, 20)] {
        let r = resolve(&read(&text("changed", &id, n)).unwrap(), &recs, &[]).unwrap();
        assert_eq!(r.changed, [local.id()], "{id} {n}");
        let r = resolve(
            &read(&format!("relocate n => :: fresh\n{}", text("kept", &id, n))).unwrap(),
            &recs,
            &[],
        )
        .unwrap();
        assert_eq!(r.kept, [local.id()], "{id} {n}");
    }
    // The raw `KeyId` of the TU-local unit: `no unit`, with the hint naming both unit ids
    // and their files.
    for n in [16, 64] {
        let got = err(&text("changed", &local.id(), n), &recs, &[]);
        assert_eq!((got.line, got.kind), (1, ErrorKind::NoUnit), "{got}");
        assert!(got.detail.contains("TU-local"), "{got}");
        for (u, f) in [(ua, "/s/a.cpp"), (ub, "/s/b.cpp")] {
            assert!(got.detail.contains(&format!("@{u} ({f})")), "{got}");
        }
    }
    // A program-wide record still answers to its `KeyId`.
    let r = resolve(&read(&text("changed", &fx.c.id(), 16)).unwrap(), &recs, &[]).unwrap();
    assert_eq!(r.changed, [fx.c.id()]);
    // Two unit ids that share 16 digits: the prefix is `ambiguous`, both listed in
    // full; more digits pick one.
    let mut a = rec(&key(KeyKind::Variable, Parent::Root, ident("a"), None), "a");
    let mut b = rec(&key(KeyKind::Variable, Parent::Root, ident("b"), None), "b");
    a.id = Digest([0xab; 32]);
    a.unit_id = Some(a.id);
    let mut bid = [0xab; 32];
    bid[31] = 0xcd;
    b.id = Digest(bid);
    b.unit_id = Some(b.id);
    let mut recs2 = recs.clone();
    recs2.extend([a.clone(), b.clone()]);
    let recs2 = sorted(recs2);
    for first in [false, true] {
        // Either order of the records: never the first.
        let mut rs = recs2.clone();
        if first {
            rs.reverse();
        }
        let got = err(&text("changed", &a.id, 16), &rs, &[]);
        assert_eq!((got.line, got.kind), (1, ErrorKind::Ambiguous), "{got}");
        assert!(got.detail.contains(&format!("@{}", a.id)), "{got}");
        assert!(got.detail.contains(&format!("@{}", b.id)), "{got}");
    }
    let r = resolve(&read(&text("changed", &b.id, 64)).unwrap(), &recs2, &[]).unwrap();
    assert_eq!(r.changed, [b.id]);
    // A local record that is not TU-local (a using-declaration: no linkage, not in an
    // unnamed namespace; `Record::tu_local`) has its `KeyId` for unit id, as the fold
    // names it (the planner's `kept`): it binds by it, and by no file's
    // `local_unit_key`.
    let ud = key(KeyKind::UsingDeclaration, Parent::Unit(fx.n.id()), ident("g"), None);
    let mut u = rec(&ud, "n::<using dep::g>");
    u.local = true;
    u.files = vec![b"/s/a.cpp".to_vec()];
    let recs3 = sorted([recs.clone(), vec![u]].concat());
    let kept = |id: &Digest| format!("relocate n => :: fresh\n{}", text("kept", id, 16));
    let r = resolve(&read(&kept(&ud.id())).unwrap(), &recs3, &[]).unwrap();
    assert_eq!(r.kept, [ud.id()]);
    let got = err(&kept(&local_unit_key(&ud.id(), b"/s/a.cpp")), &recs3, &[]);
    assert_eq!((got.line, got.kind), (2, ErrorKind::NoUnit), "{got}");
}

// WP-220 fix round 2 (design §1.2): `placed` resolves in the post-images
// under the rules, as `created` does, and writes its key in `created` and
// `kept`; it is refused as `kept` is, and a key both `placed` and
// `created`, or `placed` and `kept`, is `Duplicate`.
#[test]
fn wp220_placed() {
    let p = pre();
    let lines = read("relocate n => :: fresh\nplaced fresh::compat\ncreated fresh::add\n").unwrap();
    let r = resolve(&lines, &p.recs, &[]).unwrap();
    let var = |name: &str| key(KeyKind::Variable, Parent::Unit(p.n.id()), ident(name), None);
    let (compat, add) = (var("compat"), var("add"));
    let mapped = sorted(vec![
        rec(&p.n, "fresh"),
        rec(&compat, "fresh::compat"),
        rec(&add, "fresh::add"),
        rec(&p.c, "fresh::C"),
        rec(&p.f_char, "fresh::f(char)"),
    ]);
    let (d, bound) = finish_bound(&lines, r.clone(), &mapped).unwrap();
    assert_eq!(d.kept(), [compat.id()]);
    let mut created = vec![compat.id(), add.id()];
    created.sort_unstable();
    assert_eq!(d.created(), created);
    assert_eq!(
        bound[0].to_string(),
        format!("placed {} [variable] fresh::compat post", &compat.id().to_string()[..16])
    );
    assert_eq!(
        bound[1].to_string(),
        format!("created {} [variable] fresh::add post", &add.id().to_string()[..16])
    );
    let fin = |text: &str| {
        let lines = read(text).unwrap();
        let r = resolve(&lines, &p.recs, &[]).unwrap();
        finish(&lines, r, &mapped)
    };
    let e = fin("relocate n => :: fresh\nplaced fresh::compat\ncreated fresh::compat").unwrap_err();
    assert_eq!((e.line, e.kind), (3, ErrorKind::Duplicate), "{e}");
    let e = fin("relocate n => :: fresh\ncreated fresh::compat\nplaced fresh::compat").unwrap_err();
    assert_eq!((e.line, e.kind), (3, ErrorKind::Duplicate), "{e}");
    let e = fin("relocate n => :: fresh\nkept n::C\nplaced fresh::C").unwrap_err();
    assert_eq!((e.line, e.kind), (3, ErrorKind::Duplicate), "{e}");
    let e = fin("relocate n => :: fresh\nplaced fresh").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "{e}");
    let e = fin("relocate n => :: fresh\nremoved n::C\nplaced fresh::C").unwrap_err();
    assert_eq!((e.line, e.kind), (3, ErrorKind::Refused), "{e}");
    let e = fin("relocate n::f(char) => :: g\nplaced fresh::f(char)").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "{e}");
    assert!(e.detail.contains("the key rule 0 produces"), "{e}");
    let e = fin("placed fresh::compat").unwrap_err();
    assert_eq!((e.line, e.kind), (1, ErrorKind::Refused), "{e}");
    let e = fin("relocate n => :: fresh\nplaced nothing").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::NoUnit), "{e}");
}

// ---------------------------------------------------------------------------
// WP-220 fix round 4 (design 220r2 §2): `stayer` and its cover

/// The pre-image of the `stayer` tests: [`pre`]'s, and under `n` a nested
/// namespace `n::inner` holding `Outer`, whose member class `Inner` has a
/// member `g`; a C-linkage function `cf` with a local class `L`; a builtin;
/// a unit whose parent has no record; and two units each the other's parent
/// (a chain no record count can end).
struct StayPre {
    p: Pre,
    recs: Vec<Record>,
    m: Key,
    op: Key,
    outer: Key,
    inner_g: Key,
    cf: Key,
    local: Key,
    bi: Key,
    orphan: Key,
    loop_a: Digest,
}

fn stay_pre() -> StayPre {
    let p = pre();
    let m = key(KeyKind::Namespace, Parent::Root, ident("m"), None);
    let op =
        key(KeyKind::Function, Parent::Unit(p.c.id()), Name::Operator(7), Some(Digest([3; 32])));
    let ns_inner = key(KeyKind::Namespace, Parent::Unit(p.n.id()), ident("inner"), None);
    let outer = key(KeyKind::Class, Parent::Unit(ns_inner.id()), ident("Outer"), None);
    let inner = key(KeyKind::Class, Parent::Unit(outer.id()), ident("Inner"), None);
    let inner_g =
        key(KeyKind::Function, Parent::Unit(inner.id()), ident("g"), Some(Digest([8; 32])));
    let cf = key(KeyKind::Function, Parent::CLinkage, ident("cf"), None);
    let local = key(KeyKind::Class, Parent::Unit(cf.id()), ident("L"), None);
    let bi = key(KeyKind::Function, Parent::Builtin, ident("bf"), Some(Digest([5; 32])));
    let orphan = key(KeyKind::Variable, Parent::Unit(Digest([6; 32])), ident("o"), None);
    // Two records, each the other's parent: ids set by hand.
    let (la, lb) = (Digest([0xa1; 32]), Digest([0xb1; 32]));
    let mut ra = rec(&key(KeyKind::Class, Parent::Unit(lb), ident("LA"), None), "x::LA");
    let mut rb = rec(&key(KeyKind::Class, Parent::Unit(la), ident("LB"), None), "x::LB");
    ra.id = la;
    ra.unit_id = Some(la);
    rb.id = lb;
    rb.unit_id = Some(lb);
    let mut recs = p.recs.clone();
    recs.extend([
        rec(&ns_inner, "n::inner"),
        rec(&outer, "n::inner::Outer"),
        rec(&inner, "n::inner::Outer::Inner"),
        rec(&inner_g, "n::inner::Outer::Inner::g()"),
        rec(&cf, "cf()"),
        rec(&local, "cf()::L"),
        rec(&bi, "bf()"),
        rec(&orphan, "x::o"),
        ra,
        rb,
    ]);
    StayPre { recs: sorted(recs), p, m, op, outer, inner_g, cf, local, bi, orphan, loop_a: la }
}

fn short(id: Digest) -> String {
    id.to_string()[..16].to_owned()
}

/// `text` resolved in `recs` and finished with no post-image: the kept list
/// and the output lines.
fn stayed(text: &str, recs: &[Record]) -> (Vec<Digest>, Vec<String>) {
    let lines = read(text).unwrap();
    let r = resolve(&lines, recs, &[]).unwrap_or_else(|e| panic!("{text}: {e}"));
    let (d, bound) = finish_bound(&lines, r, &[]).unwrap();
    (d.kept().to_vec(), bound.iter().map(ToString::to_string).collect())
}

// `read`: the line form, and `needs`: the pre-images only.
#[test]
fn stayer_line_form() {
    assert_eq!(
        read("stayer  [class] a::B ").unwrap(),
        [(1, Line::Stayer(ent(Some(KeyKind::Class), "a::B")))]
    );
    assert_eq!(
        read("stayer @0123456789abcdef").unwrap(),
        [(1, Line::Stayer(ent(None, "@0123456789abcdef")))]
    );
    assert_eq!(read("stayer").unwrap_err().kind, ErrorKind::Syntax);
    assert_eq!(needs(&read("stayer a").unwrap()), Needs { post: false, post_mapped: false });
}

// Row 1: a key whose parent is a namespace or the root covers itself.
#[test]
fn stayer_cover_own() {
    let s = stay_pre();
    let (kept, out) = stayed("relocate n => :: fresh\nstayer n::C\n", &s.recs);
    assert_eq!(kept, [s.p.c.id()]);
    assert_eq!(out, [format!("stayer {0} [class] n::C pre => {0} own", short(s.p.c.id()))]);
    // By key, the same.
    let (kept, out) = stayed(&format!("relocate n => :: fresh\nstayer @{}\n", s.p.c.id()), &s.recs);
    assert_eq!(kept, [s.p.c.id()]);
    assert_eq!(out, [format!("stayer {0} [class] n::C pre => {0} own", short(s.p.c.id()))]);
    // The root's member.
    let g = key(KeyKind::Variable, Parent::Root, ident("gv"), None);
    let mut recs = s.recs.clone();
    recs.push(rec(&g, "gv"));
    let (kept, out) = stayed("relocate n => :: fresh\nstayer gv\n", &sorted(recs));
    assert_eq!(kept, [g.id()]);
    assert_eq!(out, [format!("stayer {0} [variable] gv pre => {0} own", short(g.id()))]);
}

// Row 2: a key that follows an owner is covered by the nearest unit of its
// chain whose own parent is a namespace or the root: `n::C` for its member,
// `Outer` (not `Inner`, not `n::inner`, not `n`) for a member of a nested
// class in a nested namespace.
#[test]
fn stayer_cover_owner() {
    let s = stay_pre();
    let (kept, out) = stayed("relocate n => :: fresh\nstayer n::C::operator+(n::C)\n", &s.recs);
    assert_eq!(kept, [s.p.c.id()]);
    assert_eq!(
        out,
        [format!(
            "stayer {} [function] n::C::operator+(n::C) pre => {} owner",
            short(s.op.id()),
            short(s.p.c.id())
        )]
    );
    let (kept, out) =
        stayed("relocate n => :: fresh\nstayer n::inner::Outer::Inner::g()\n", &s.recs);
    assert_eq!(kept, [s.outer.id()]);
    assert_eq!(
        out,
        [format!(
            "stayer {} [function] n::inner::Outer::Inner::g() pre => {} owner",
            short(s.inner_g.id()),
            short(s.outer.id())
        )]
    );
}

// Row 3: a namespace covers itself (verify: `unfit`, or the reader's refusal).
#[test]
fn stayer_cover_namespace() {
    let s = stay_pre();
    let (kept, out) = stayed("relocate n => :: fresh\nstayer m\n", &s.recs);
    assert_eq!(kept, [s.m.id()]);
    assert_eq!(out, [format!("stayer {0} [namespace] m pre => {0} unfit", short(s.m.id()))]);
}

// Row 4: C language linkage or a builtin anywhere on the chain: the key
// itself, `unfit`; never refused for its kind (V1: the key is written and
// verify rejects the run).
#[test]
fn stayer_cover_c_linkage_and_builtin() {
    let s = stay_pre();
    for (text, k, kind) in
        [("cf()", &s.cf, "function"), ("cf()::L", &s.local, "class"), ("bf()", &s.bi, "function")]
    {
        let (kept, out) = stayed(&format!("relocate n => :: fresh\nstayer {text}\n"), &s.recs);
        assert_eq!(kept, [k.id()], "{text}");
        assert_eq!(out, [format!("stayer {0} [{kind}] {text} pre => {0} unfit", short(k.id()))]);
    }
}

// Row 5: a link with no record, or a chain longer than the record count:
// the key itself, `unfit`.
#[test]
fn stayer_cover_broken_chain() {
    let s = stay_pre();
    let (kept, out) = stayed("relocate n => :: fresh\nstayer x::o\n", &s.recs);
    assert_eq!(kept, [s.orphan.id()]);
    assert_eq!(out, [format!("stayer {0} [variable] x::o pre => {0} unfit", short(s.orphan.id()))]);
    let (kept, out) = stayed("relocate n => :: fresh\nstayer x::LA\n", &s.recs);
    assert_eq!(kept, [s.loop_a]);
    assert_eq!(out, [format!("stayer {0} [class] x::LA pre => {0} unfit", short(s.loop_a))]);
}

// One entry per cover: two stayers of one cover, and a stayer beside a
// `kept` of that key in either order, are not `Duplicate`; `placed` of a
// stayer's cover is.
#[test]
fn stayer_cover_is_idempotent() {
    let s = stay_pre();
    let text = "relocate n => :: fresh\nstayer n::C::operator+(n::C)\nstayer n::C\nkept n::C\n";
    let (kept, out) = stayed(text, &s.recs);
    assert_eq!(kept, [s.p.c.id()]);
    assert_eq!(out.len(), 3, "{out:?}");
    let (kept, _) = stayed("relocate n => :: fresh\nkept n::C\nstayer n::C\n", &s.recs);
    assert_eq!(kept, [s.p.c.id()]);
    let lines = read("relocate n => :: fresh\nstayer n::C\nplaced fresh::C\n").unwrap();
    let r = resolve(&lines, &s.recs, &[]).unwrap();
    let e = finish(&lines, r, &sorted(vec![rec(&s.p.n, "fresh"), rec(&s.p.c, "fresh::C")]))
        .unwrap_err();
    assert_eq!((e.line, e.kind), (3, ErrorKind::Duplicate), "{e}");
}

// A `stayer` line is refused only where the container could not be
// written or read: `NoUnit`, `Ambiguous`, `Fallback`, a cover a rule
// produces or also `removed`, no rule.
#[test]
fn stayer_refusals() {
    let s = stay_pre();
    let e = err("relocate n => :: fresh\nstayer nothing", &s.recs, &[]);
    assert_eq!((e.line, e.kind), (2, ErrorKind::NoUnit), "{e}");
    let e = err("relocate n => :: fresh\nstayer n::f(int)", &s.recs, &[]);
    assert_eq!((e.line, e.kind), (2, ErrorKind::Ambiguous), "{e}");
    let e = err("relocate n => :: fresh\nstayer n::C::<friend>", &s.recs, &[]);
    assert_eq!((e.line, e.kind), (2, ErrorKind::Fallback), "{e}");
    let refused = |text: &str, line: u64, has: &str| {
        let e = err(text, &s.recs, &[]);
        assert_eq!((e.line, e.kind), (line, ErrorKind::Refused), "{text}: {e}");
        assert!(e.detail.contains(has), "{text}: {e}");
    };
    refused(
        "relocate n => :: fresh\nremoved n::C\nstayer n::C::operator+(n::C)",
        3,
        "both `stayer` and `removed`",
    );
    refused(
        "relocate n => :: fresh\nstayer n::C::operator+(n::C)\nremoved n::C",
        2,
        "(covered by `n::C`)",
    );
    refused("relocate n::C => :: D\nstayer n::C", 2, "the key rule 0 produces");
    refused("stayer n::C", 1, "`stayer` without a rule");
}

// Check 1 (design 220r2 §2): `uncovered` returns each stayer whose cover is
// not in the kept list, and nothing when every cover is.
#[test]
fn stayer_uncovered_is_refused() {
    let s = stay_pre();
    let stayers = [s.op.id(), s.cf.id(), s.p.c.id()];
    let mut all = vec![s.p.c.id(), s.cf.id()];
    all.sort_unstable();
    assert!(uncovered(&stayers, &all, &s.recs).is_empty());
    // The owner's key covers its member: the member's own key does not.
    assert_eq!(uncovered(&stayers, &[s.cf.id()], &s.recs), [s.op.id(), s.p.c.id()]);
    assert_eq!(uncovered(&stayers, &[s.p.c.id()], &s.recs), [s.cf.id()]);
    assert_eq!(uncovered(&[s.op.id()], &[s.op.id()], &s.recs), [s.op.id()]);
}

// Review 220e MF1 (class: an unguarded wiring of a fail-closed check):
// check 1 as `slip declare` runs it (`check_covered`, called between
// `finish_bound` and the first write), on records Kiln's walk gives.
//
// Through `main` this cannot fail: each stayer's cover enters `kept` in the
// resolve arm that binds its line, and `check_covered` recomputes the cover
// from the same records, so a real `slip declare` writes its container (the
// first half below). The closest shape is the container `main` would write
// with the cover taken out of `kept` (a hostile container): status 2, one
// "covered by no kept key" line per uncovered stayer, and `None` is what
// lets `declare` go on to write `--out`. Mutant o1 (`if !missing.is_empty()`
// made `false && ...`) returns `None` here, and this test fails.
#[test]
fn stayer_uncovered_through_main_exits_2() {
    let src = "namespace n { struct C { int g(); int v; }; inline int h() { return 1; } }\n";
    let recs = records_of(src, &RuleTable::default());
    let id = |name: &str| {
        recs.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("{name}: {recs:?}")).id
    };
    let (cls, member, free) = (id("n::C"), id("n::C::g()"), id("n::h()"));
    let text = "relocate n => :: fresh\nstayer n::C::g()\nstayer n::h()\n";
    let lines = read(text).unwrap();
    let r = resolve(&lines, &recs, &[]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.stayers, [member, free]);
    let (d, _) = finish_bound(&lines, r.clone(), &[]).unwrap();
    let mut want = vec![cls, free];
    want.sort_unstable();
    assert_eq!(d.kept(), want.as_slice(), "the covers: `C` for its member, `h` itself");
    // `main`'s container: every cover kept, nothing said, the write goes on.
    let mut err = Vec::new();
    assert_eq!(check_covered(&r.stayers, d.kept(), &recs, &mut err), None);
    assert!(err.is_empty(), "{}", String::from_utf8_lossy(&err));
    // The hostile container: `C` (the cover of `g`) taken out of `kept`.
    for (gone, stayer) in [(cls, member), (free, free)] {
        let hostile: Vec<Digest> = d.kept().iter().copied().filter(|&k| k != gone).collect();
        let mut err = Vec::new();
        assert_eq!(check_covered(&r.stayers, &hostile, &recs, &mut err), Some(2));
        assert_eq!(
            String::from_utf8(err).unwrap(),
            format!("slip: declare: stayer {} is covered by no kept key\n", short(stayer))
        );
    }
}

// WP-111 item 4, spec/verify.md §2.1 rule 1: a `relocate` line whose entity
// is a dependency entity (the pre-images' `Facts`) and not a namespace is
// `DependencyEntity`, at its line, in file order with the other errors;
// a namespace that is one is accepted (its rule applies in the owned
// view); an exemption of a dependency entity is accepted.
#[test]
fn s2_3_dependency_entity() {
    let p = pre();
    let facts = Facts {
        dependency: [p.c.id(), p.n.id(), p.f_char.id()].into_iter().collect(),
        ..Facts::default()
    };
    let go = |text: &str| resolve_with(&read(text).unwrap(), &p.recs, &[], &facts);
    let e = go("changed n::C\nrelocate n::C => :: D").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::DependencyEntity), "{e}");
    assert!(e.detail.starts_with("`n::C` is a dependency entity"), "{e}");
    let e = go("relocate [function] n::f(char) => n :: g\nchanged nothing").unwrap_err();
    assert_eq!((e.line, e.kind), (1, ErrorKind::DependencyEntity), "{e}");
    assert!(go("relocate n => :: fresh\nchanged n::C\nremoved n::C").is_ok());
    assert!(go("relocate [function] n::f(int) => :: g").is_ok());
    // Without facts (records written by hand), accepted.
    assert!(resolve(&read("relocate n::C => :: D").unwrap(), &p.recs, &[]).is_ok());
}

// §2.3 "An entity with C language linkage" (the coordinator's ruling on
// WP-111): the line is accepted, its parent resolved and checked like any
// other, and the rule keeps the parent `c_linkage`: the two spellings of
// the new parent give one rule and one `rules_id`; a parent that resolves
// to nothing is an error; moving the function between namespaces without
// renaming it gives a rule that maps its key to itself.
#[test]
fn s2_3_c_linkage() {
    let p = pre();
    let c_fn = key(KeyKind::Function, Parent::CLinkage, ident("c_fn"), None);
    let mut recs = p.recs.clone();
    recs.push(rec(&c_fn, "n::c_fn(int)"));
    let post = sorted(vec![rec(&p.n, "n")]);
    let table = |text: &str| resolve(&read(text).unwrap(), &recs, &post).unwrap().rules;
    let want = Rule {
        parent: Parent::CLinkage,
        kind: KeyKind::Function,
        name: ident("c_fn2"),
        disc: None,
        to_parent: Parent::CLinkage,
        to_name: ident("c_fn"),
    };
    let (named, plain) =
        (table("relocate n::c_fn(int) => n :: c_fn2"), table("relocate n::c_fn(int) => :: c_fn2"));
    assert_eq!(named.rules(), std::slice::from_ref(&want));
    assert_eq!((named.rules(), named.id()), (plain.rules(), plain.id()));
    // The parent is resolved in the post-images like any other.
    let e = err("changed n::C\nrelocate n::c_fn(int) => nowhere :: c_fn2", &recs, &post);
    assert_eq!((e.line, e.kind), (2, ErrorKind::NoUnit), "{e}");
    // Moved, not renamed: no key changes, so the line is accepted and
    // writes no rule (WP-111 review, F1: an identity rule is refused, and
    // beside a rename it would hide the rename); `unwritten` names it.
    for text in ["relocate n::c_fn(int) => n :: =", "relocate n::c_fn(int) => :: c_fn"] {
        let r = resolve(&read(&format!("changed n::C\n{text}")).unwrap(), &recs, &post).unwrap();
        assert!(r.rules.is_empty(), "{text}");
        assert_eq!(r.unwritten, [2], "{text}");
    }
    let r = resolve(
        &read("relocate n::c_fn(int) => n :: =\nrelocate n::c_fn(int) => n :: c_fn2").unwrap(),
        &recs,
        &post,
    )
    .unwrap();
    assert_eq!(
        (r.rules.rules(), r.unwritten.as_slice()),
        ([want.clone()].as_slice(), [1].as_slice())
    );
    assert_eq!(r.rules.map(c_fn.clone()), c_fn);
    // Its parent is still resolved.
    let e = err("relocate n::c_fn(int) => nowhere :: =", &recs, &post);
    assert_eq!((e.line, e.kind), (1, ErrorKind::NoUnit), "{e}");
    // A C function's rule looks nothing up: no `Order` with a later line
    // that relocates the namespace it names.
    assert!(
        resolve(
            &read("relocate n::c_fn(int) => n :: c_fn2\nrelocate n => :: m").unwrap(),
            &recs,
            &post
        )
        .is_ok()
    );
}

// The rename of a C function, end to end: verified with the line, a real
// finding without it.
#[test]
fn loop_c_function_renamed() {
    let pre =
        "namespace legacy { extern \"C\" int c_fn(int); }\nint u() { return legacy::c_fn(1); }\n";
    let post =
        "namespace legacy { extern \"C\" int c_fn2(int); }\nint u() { return legacy::c_fn2(1); }\n";
    for text in [
        "relocate legacy::c_fn(int) => legacy :: c_fn2\n",
        "relocate legacy::c_fn(int) => :: c_fn2\n",
    ] {
        let d = verified(pre, post, text);
        assert_eq!(d.rules().rules()[0].parent, Parent::CLinkage, "{text}");
    }
}

// WP-111, "Added after the review of WP-103": a line whose new parent, or a
// namespace or class around it, a later line relocates is refused at the
// later line (`Order`), naming the earlier; in the other order both lines
// are accepted (`a_parent_mapped_by_the_lines_above`,
// `a_parent_mapped_up_its_chain`). A later line that relocates something
// else is accepted.
#[test]
fn s2_3_order_of_lines() {
    let p = pre();
    let top = key(KeyKind::Namespace, Parent::Root, ident("top"), None);
    let mid = key(KeyKind::Namespace, Parent::Unit(top.id()), ident("mid"), None);
    let post = sorted(vec![rec(&top, "top"), rec(&mid, "top::mid")]);
    // An enclosing namespace of the new parent, two lines apart.
    let e =
        err("relocate n::C => top::mid :: =\nchanged n::C\nrelocate m => :: top", &p.recs, &post);
    assert_eq!((e.line, e.kind), (3, ErrorKind::Order), "{e}");
    assert!(e.detail.contains("`top::mid`") && e.detail.contains("before line 1"), "{e}");
    // The parent itself.
    let e = err("relocate n::C => top::mid :: =\nrelocate m => top :: mid", &p.recs, &post);
    assert_eq!((e.line, e.kind), (2, ErrorKind::Order), "{e}");
    for ok in [
        "relocate m => :: top\nrelocate n::C => top::mid :: =",
        "relocate n::C => top::mid :: =\nrelocate [function] n::f(int) => top :: g",
        "relocate n::C => top::mid :: =\nrelocate n => :: top2",
    ] {
        assert!(resolve(&read(ok).unwrap(), &p.recs, &post).is_ok(), "{ok}");
    }
}

/// What [`every_order`] resolves each order with.
type Resolver<'a> = dyn Fn(&[(u64, Line)]) -> Result<RuleTable, LineError> + 'a;

/// Every order of `lines` (renumbered from 1): each is either refused with
/// `Order` or gives `want`'s table; at least one is accepted.
fn every_order(lines: &[(u64, Line)], go: &Resolver) -> Digest {
    let n = lines.len();
    assert!(n <= 6, "{n} lines: too many orders");
    let mut idx: Vec<usize> = (0..n).collect();
    let mut ids = std::collections::BTreeSet::new();
    let (mut accepted, mut refused) = (0, 0);
    // Heap's algorithm, iterative.
    let mut c = vec![0usize; n];
    let mut visit = |idx: &[usize]| {
        let order: Vec<(u64, Line)> =
            idx.iter().enumerate().map(|(i, &j)| (i as u64 + 1, lines[j].1.clone())).collect();
        match go(&order) {
            Ok(t) => {
                ids.insert(t.id());
                accepted += 1;
            }
            Err(e) => {
                assert_eq!(e.kind, ErrorKind::Order, "{order:?}: {e}");
                refused += 1;
            }
        }
    };
    visit(&idx);
    let mut i = 0;
    while i < n {
        if c[i] < i {
            if i % 2 == 0 {
                idx.swap(0, i);
            } else {
                idx.swap(c[i], i);
            }
            visit(&idx);
            c[i] += 1;
            i = 0;
        } else {
            c[i] = 0;
            i += 1;
        }
    }
    assert!(accepted > 0, "no order accepted");
    assert_eq!(ids.len(), 1, "{accepted} accepted orders, {refused} refused, {} tables", ids.len());
    ids.into_iter().next().unwrap()
}

// WP-111, "Added after the review of WP-103", and spec/verify.md §2.3: every
// order of a file's lines that `declare` accepts gives one rule table (one
// `rules_id`), the others are `Order`. Over hand-written records; the
// rules suite's cases are permuted in `the_rules_suite_resolves_alike`.
#[test]
fn s2_3_every_accepted_order_gives_one_table() {
    let p = pre();
    let fresh = key(KeyKind::Namespace, Parent::Root, ident("fresh"), None);
    let deep = key(KeyKind::Namespace, Parent::Unit(fresh.id()), ident("deep"), None);
    let top = key(KeyKind::Namespace, Parent::Root, ident("top"), None);
    let mid = key(KeyKind::Namespace, Parent::Unit(top.id()), ident("mid"), None);
    let post = sorted(vec![
        rec(&fresh, "fresh"),
        rec(&deep, "fresh::deep"),
        rec(&top, "top"),
        rec(&mid, "top::mid"),
    ]);
    for text in [
        "relocate n => :: fresh\nrelocate n::C => fresh::deep :: =\nchanged n::C",
        "relocate m => :: top\nrelocate n::C => top::mid :: =\nrelocate [function] n::f(char) => top::mid :: h\nrelocate n => :: fresh",
        "relocate n => :: fresh\nrelocate m => fresh :: deep\nrelocate n::C => fresh::deep :: D",
        "relocate [function] n::f(int) => top :: g\nrelocate n::C => top::mid :: =\nremoved n::C",
    ] {
        let lines = read(text).unwrap();
        let go = |l: &[(u64, Line)]| resolve(l, &p.recs, &post).map(|r| r.rules);
        let id = every_order(&lines, &go);
        // `rules_id` of the `Declared` is a function of the table.
        let r = resolve(&lines, &p.recs, &post).unwrap_or_else(|e| panic!("{text}: {e}"));
        let d = finish(&lines, r, &[]).unwrap();
        assert_eq!(d.rules().id(), id, "{text}");
    }
}

// ---------------------------------------------------------------------------
// The loop over parsed snippets

/// Parses `source` as `main.cpp` and gives `f` the input on a stack the
/// walk can use.
fn with_input<R: Send>(source: &str, f: impl FnOnce(&Input<'_>) -> R + Send) -> R {
    let files = [("main.cpp", source)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    let (r, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        let r = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope, || {
                    f(&Input {
                        ast,
                        sm,
                        subject_path: &|file| paths.get(file.index()).cloned().unwrap_or_default(),
                        inclusions: Some(inclusions),
                    })
                })
                .expect("a thread for the walk")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        });
        (r, p.errors)
    })
    .expect("the snippet parses");
    assert_eq!(errors, 0, "{source}");
    r
}

fn records_of(source: &str, rules: &RuleTable) -> Vec<Record> {
    with_input(source, |i| records(i, rules, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]))
        .expect("records")
}

fn digest_of(source: &str, rules: &RuleTable) -> Output {
    with_input(source, |i| {
        slip_digest::digest(
            i,
            &Options {
                rules,
                read_only: slip_digest::ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                owned_lists: false,
            },
        )
    })
}

fn findings(pre: &Output, post: &Output, ex: &Exemptions) -> Vec<FindingKind> {
    named_findings(pre, post, ex).into_iter().map(|(k, _)| k).collect()
}

/// The findings with the name of their key (in either image).
fn named_findings(pre: &Output, post: &Output, ex: &Exemptions) -> Vec<(FindingKind, String)> {
    let p: Vec<&Group> = pre.digests.groups.iter().collect();
    let q: Vec<&Group> = post.digests.groups.iter().collect();
    let c = compare_groups(&p, &q, ex).expect("groups compare");
    let name = |k: Option<Digest>| {
        let find = |o: &Output| o.names.iter().find(|(n, _)| Some(*n) == k).map(|(_, s)| s.clone());
        find(pre).or_else(|| find(post)).unwrap_or_default()
    };
    c.findings.iter().map(|f| (f.kind, name(f.key))).collect()
}

/// The command's loop: the `Declared` of `text` over `pre` and `post`,
/// then what verification finds with it, and without it.
fn round_trip(pre: &str, post: &str, text: &str) -> (Declared, Vec<FindingKind>, Vec<FindingKind>) {
    let lines = read(text).unwrap();
    let empty = RuleTable::empty();
    let pre_r = records_of(pre, &empty);
    let post_r = if needs(&lines).post { records_of(post, &empty) } else { Vec::new() };
    let resolved = resolve(&lines, &pre_r, &post_r)
        .unwrap_or_else(|e| panic!("{e}\npre {pre_r:#?}\npost {post_r:#?}"));
    let mapped =
        if needs(&lines).post_mapped { records_of(post, &resolved.rules) } else { Vec::new() };
    let declared = finish(&lines, resolved, &mapped).unwrap_or_else(|e| panic!("{e}\n{mapped:#?}"));
    let pre_d = digest_of(pre, &empty);
    let with =
        findings(&pre_d, &digest_of(post, declared.rules()), &Exemptions::from_declared(&declared));
    let without = findings(&pre_d, &digest_of(post, &empty), &Exemptions::none());
    (declared, with, without)
}

fn real(k: FindingKind) -> bool {
    matches!(
        k,
        FindingKind::Changed
            | FindingKind::Removed
            | FindingKind::Added
            | FindingKind::DerivedChanged
    )
}

/// Verified with the declaration, no finding at all; a real finding
/// without it.
fn verified(pre: &str, post: &str, text: &str) -> Declared {
    let (declared, with, without) = round_trip(pre, post, text);
    assert!(with.is_empty(), "with the declaration: {with:?}\n{text}");
    assert!(without.iter().copied().any(real), "without it: {without:?}");
    declared
}

// Function bodies and initialisers are pending areas of the digest
// (indeterminate), so the snippets below refer to the entities moved from
// declarations; `loop_with_bodies` has bodies and leaves only
// indeterminate findings.

// A namespace moved to the global namespace, its old parent kept alive.
#[test]
fn loop_namespace_to_the_global_namespace() {
    let pre = "namespace acme { namespace inner { struct S; void f(S *); } int keep; }\n\
               using T = acme::inner::S;\nvoid g(T *, acme::inner::S *);\n";
    let post = "namespace acme { int keep; }\nnamespace inner { struct S; void f(S *); }\n\
                using T = inner::S;\nvoid g(T *, inner::S *);\n";
    let d = verified(pre, post, "relocate acme::inner => :: inner\n");
    assert_eq!(d.rules().rules().len(), 1);
}

// §2.3, WP-111 review F1: a namespace split in two (`legacy`'s members
// partly to `acme`, partly to `acme2`) is declared per member: it verifies,
// and a member moved to the wrong half is a finding. Two namespace rules
// for it are no table (`duplicates`).
#[test]
fn loop_namespace_split_per_member() {
    let pre = "namespace legacy { struct A; struct B; struct C; }\n\
               void u(legacy::A *, legacy::B *, legacy::C *);\n";
    let post = "namespace acme { struct A; }\nnamespace acme2 { struct B; }\n\
                namespace legacy { struct C; }\n\
                void u(acme::A *, acme2::B *, legacy::C *);\n";
    let text = "relocate legacy::A => acme :: =\nrelocate legacy::B => acme2 :: =\n\
                created acme\ncreated acme2\n";
    let d = verified(pre, post, text);
    assert_eq!(d.rules().rules().len(), 2);
    // The halves swapped: each member is where the other's line says.
    let wrong = "namespace acme { struct B; }\nnamespace acme2 { struct A; }\n\
                 namespace legacy { struct C; }\n\
                 void u(acme2::A *, acme::B *, legacy::C *);\n";
    let (_, with, _) = round_trip(pre, wrong, text);
    assert!(with.iter().copied().any(real), "{with:?}");
}

// A namespace into an existing namespace.
#[test]
fn loop_namespace_into_an_existing_one() {
    let pre = "namespace a { struct X; }\nnamespace b { struct Y; }\nusing Z = a::X;\n";
    let post = "namespace b { struct Y; namespace a { struct X; } }\nusing Z = b::a::X;\n";
    verified(pre, post, "relocate a => b :: a\n");
}

// Into a namespace another line relocates: `old` becomes `fresh`, and
// `x::T` goes into it; `x` stays.
#[test]
fn loop_into_a_relocated_namespace() {
    let pre = "namespace old { struct V; }\nnamespace x { struct T; struct W; }\nusing U = x::T;\nusing R = old::V;\n";
    let post = "namespace fresh { struct V; struct T; }\nnamespace x { struct W; }\nusing U = fresh::T;\nusing R = fresh::V;\n";
    verified(pre, post, "relocate old => :: fresh\nrelocate x::T => fresh :: T\n");
}

// A member function renamed.
#[test]
fn loop_member_function_renamed() {
    let pre = "struct C { void m(int); void k(); };\n";
    let post = "struct C { void n(int); void k(); };\n";
    verified(pre, post, "relocate C::m(int) => C :: n\n");
}

// A class renamed, with a use; its member named under the new parent with
// `=`, which is an identity rule and changes nothing.
#[test]
fn loop_class_renamed() {
    let pre = "struct C { void m(int); };\nvoid use(C *);\n";
    let post = "struct D { void m(int); };\nvoid use(D *);\n";
    verified(pre, post, "relocate C => :: D\n");
    // The member's line beside its class's is a rule that changes nothing
    // (`D::m` maps to `C::m` through the class's rule already): refused
    // (WP-111 review F1; before, accepted as an identity rule).
    let empty = RuleTable::empty();
    let lines = read("relocate C => :: D\nrelocate C::m(int) => D :: =\n").unwrap();
    let e = resolve(&lines, &records_of(pre, &empty), &records_of(post, &empty)).unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "{e}");
}

// One overload renamed, named with its kind.
#[test]
fn loop_one_overload_renamed() {
    let pre = "namespace n { void f(int); void f(char); }\n";
    let post = "namespace n { void g(int); void f(char); }\n";
    verified(pre, post, "relocate [function] n::f(int) => n :: g\n");
}

// With bodies (pending areas): every real finding is gone, the
// indeterminate ones stay.
#[test]
fn loop_with_bodies() {
    let pre = "struct C { void m(int); };\nvoid use(C c) { c.m(1); }\n";
    let post = "struct D { void n(int); };\nvoid use(D d) { d.n(1); }\n";
    let (_, with, without) =
        round_trip(pre, post, "relocate C => :: D\nrelocate C::m(int) => D :: n\n");
    assert!(!with.iter().copied().any(real), "{with:?}");
    assert!(without.iter().copied().any(real), "{without:?}");
}

// Exemptions: a changed type, a removed and a created variable.
#[test]
fn loop_exemptions() {
    let pre = "int a;\nint b;\nint c;\n";
    let post = "long a;\nint c;\nint d;\n";
    let all = "changed a\nremoved b\ncreated d\nchanged <order>\n";
    let d = verified(pre, post, all);
    assert_eq!((d.changed().len(), d.removed().len(), d.created().len()), (2, 1, 1));
    let (_, _, without) = round_trip(pre, post, all);
    for k in [FindingKind::Changed, FindingKind::Removed, FindingKind::Added] {
        assert!(without.contains(&k), "{without:?}");
    }
    // A wrong exemption leaves the finding.
    for (text, left) in [
        ("changed c\nremoved b\ncreated d\nchanged <order>\n", FindingKind::Changed),
        ("changed a\nremoved c\ncreated d\nchanged <order>\n", FindingKind::Removed),
        ("changed a\nremoved b\nchanged <order>\n", FindingKind::Added),
    ] {
        let (_, with, _) = round_trip(pre, post, text);
        assert!(with.contains(&left), "{text}: {with:?}");
    }
}

// A wrong relocation is not verified: the rule is what verification checks.
#[test]
fn loop_a_wrong_relocation_is_found() {
    let pre = "namespace n { void f(int); void f(char); }\n";
    let post = "namespace n { void g(int); void f(char); }\n";
    let (_, with, _) = round_trip(pre, post, "relocate [function] n::f(char) => n :: g\n");
    assert!(with.iter().copied().any(real), "the wrong overload relocated: {with:?}");
}

// A change of initialisation order alone: `<order>` is changed, and
// `changed <order>` exempts it. (The loops above move namespaces and
// classes and need no `changed <order>`: their order unit is equal.)
#[test]
fn loop_order_of_initialisation() {
    let pre = "int x = 1;\nint y = 2;\n";
    let post = "int y = 2;\nint x = 1;\n";
    let empty = RuleTable::empty();
    let (pre_d, post_d) = (digest_of(pre, &empty), digest_of(post, &empty));
    let without = named_findings(&pre_d, &post_d, &Exemptions::none());
    assert!(without.contains(&(FindingKind::Changed, "<order>".to_owned())), "{without:?}");
    assert!(
        without.iter().all(|(k, n)| !real(*k) || n == "<order>"),
        "only the order changed: {without:?}"
    );
    // The initialisers are a pending area (indeterminate); every real
    // finding is gone with the exemption.
    let (d, with, _) = round_trip(pre, post, "changed <order>\n");
    assert_eq!(d.changed().len(), 1);
    assert!(!with.iter().copied().any(real), "{with:?}");
    assert!(with.iter().all(|k| *k == FindingKind::Indeterminate), "{with:?}");
}

// §2.3 `Duplicate`, two entities to one place: two namespaces relocated to
// one name have one `(parent, kind, name, disc)`, so the later line is the
// error; two overloads relocated to one name have two discriminators and
// are two rules.
#[test]
fn two_entities_relocated_to_one_place() {
    let p = pre();
    let e = err("relocate n => :: z\n\nrelocate m => :: z", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (3, ErrorKind::Duplicate), "{e}");
    let r = resolve(
        &read("relocate [function] n::f(int) => :: g\nrelocate [function] n::f(char) => :: g")
            .unwrap(),
        &p.recs,
        &[],
    )
    .unwrap();
    assert_eq!(r.rules.rules().len(), 2);
}

// `resolve` and `finish` take records in any order: shuffled records give
// what sorted ones give, for every line form and for the errors.
#[test]
fn records_in_any_order() {
    let p = pre();
    let fresh = key(KeyKind::Namespace, Parent::Root, ident("fresh"), None);
    let deep = key(KeyKind::Namespace, Parent::Unit(fresh.id()), ident("deep"), None);
    let post = sorted(vec![rec(&fresh, "fresh"), rec(&deep, "fresh::deep")]);
    let texts = [
        "relocate n => :: fresh\nrelocate n::C => fresh::deep :: =\nchanged [function] n::f(char)\nremoved n::C\n",
        "changed n::f(int)\n",
        "changed nothing\n",
        "relocate n::C::<friend> => :: =\n",
    ];
    let mut rng = 0x5eed_0055_0000_005b_u64;
    let mut shuffle = |v: &mut Vec<Record>| {
        for i in (1..v.len()).rev() {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            v.swap(i, (rng % (i as u64 + 1)) as usize);
        }
    };
    for text in texts {
        let lines = read(text).unwrap();
        let want = resolve(&lines, &p.recs, &post);
        for _ in 0..20 {
            let (mut a, mut b) = (p.recs.clone(), post.clone());
            shuffle(&mut a);
            shuffle(&mut b);
            b.reverse();
            assert_eq!(resolve(&lines, &a, &b), want, "{text}");
        }
    }
    let lines = read("created D::fresh\ncreated D::other\n").unwrap();
    let f = key(KeyKind::Variable, Parent::Root, ident("fresh"), None);
    let o = key(KeyKind::Variable, Parent::Root, ident("other"), None);
    let mut mapped = vec![rec(&f, "D::fresh"), rec(&o, "D::other")];
    let r = Resolved {
        rules: RuleTable::empty(),
        changed: vec![],
        removed: vec![],
        existing: vec![],
        existing_local: vec![],
        existing_openings: vec![],
        enumerate: false,
        members: vec![],
        unlisted: vec![],
        unwritten: vec![],
        kept: vec![],
        stayers: vec![],
        bound: vec![],
    };
    let want = finish(&lines, r.clone(), &mapped).unwrap();
    mapped.reverse();
    assert_eq!(finish(&lines, r, &mapped).unwrap(), want);
}

// §2.3: a byte order mark at the start is skipped; elsewhere it is text.
#[test]
fn a_byte_order_mark_is_skipped() {
    let l = read("\u{feff}changed a\n").unwrap();
    assert_eq!(l, vec![(1, Line::Changed(ent(None, "a")))]);
    let l = read("\u{feff}# comment\r\nremoved b").unwrap();
    assert_eq!(l, vec![(2, Line::Removed(ent(None, "b")))]);
    assert_eq!(read("changed a\n\u{feff}changed b").unwrap_err().line, 2);
}

// ---------------------------------------------------------------------------
// WP-103: `declare` and the resolver of `slip_digest`'s `tests/rules.rs`
// agree

/// The resolver of the rules suite, a second implementation of the same
/// names on purpose (`docs/wp/WP-103.md`).
#[path = "../../slip_digest/tests/common/rules.rs"]
#[allow(dead_code, reason = "only `read` and `table` are used here")]
mod digest_rules;

// For cases of `crates/slip_digest/tests/rules/` whose `rules.txt` has
// only `relocate` lines (both resolvers map a line's new parent under the
// lines above it, `spec/verify.md` §2.3), the `RuleTable`
// `declare::resolve` makes from the case's two images is the one the
// suite's resolver makes, by `id()`; and the table verifies. Among them
// pitfall row R16's good tree (`pitfalls/r16-good`) and a member of a
// class template's instantiation (`instantiated/`).
#[test]
fn the_rules_suite_resolves_alike() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../slip_digest/tests/rules");
    for case in [
        "verify/relocated-namespace",
        "parents/mapped-parent",
        "disc/overload-renamed-relocated-parameter",
        "pitfalls/r16-good",
        "instantiated/member-of-class-template-renamed",
    ] {
        let dir = root.join(case);
        let file = |f: &str| {
            std::fs::read_to_string(dir.join(f)).unwrap_or_else(|e| panic!("{case}/{f}: {e}"))
        };
        let (a, b, text) = (file("a.cpp"), file("b.cpp"), file("rules.txt"));
        let empty = RuleTable::empty();
        let (pre, post) = (records_of(&a, &empty), records_of(&b, &empty));
        let lines = read(&text).unwrap_or_else(|e| panic!("{case}: {e}"));
        let declared = resolve(&lines, &pre, &post).unwrap_or_else(|e| panic!("{case}: {e}"));
        let ours = digest_rules::read(&text).unwrap_or_else(|e| panic!("{case}: {e}"));
        let suite =
            digest_rules::table(&ours, &pre, &post).unwrap_or_else(|e| panic!("{case}: {e}"));
        assert_eq!(declared.rules.rules().len(), suite.table.rules().len(), "{case}");
        assert_eq!(declared.rules.id(), suite.table.id(), "{case}");
        // WP-111: every accepted order of the lines gives this table.
        let go = |l: &[(u64, Line)]| resolve(l, &pre, &post).map(|r| r.rules);
        assert_eq!(every_order(&lines, &go), declared.rules.id(), "{case}");
        let with =
            findings(&digest_of(&a, &empty), &digest_of(&b, &declared.rules), &Exemptions::none());
        assert!(!with.iter().copied().any(real), "{case}: {with:?}");
    }
}

// ---------------------------------------------------------------------------
// WP-111: a function a class template befriends without defining it

const FRIEND_PRE: &str = "template <class T> struct A { friend int f(int); };\nint f(int) { return 1; }\nA<int> a;\nint u() { return f(1); }\n";
const FRIEND_POST: &str = "template <class T> struct A { friend int g(int); };\nint g(int) { return 1; }\nA<int> a;\nint u() { return g(1); }\n";

/// `relocate` lines over `FRIEND_PRE`/`FRIEND_POST` with `facts` (or none):
/// the table, and the real findings of the post-image digested under it.
fn friend_case(text: &str, facts: &Facts) -> (RuleTable, Vec<(FindingKind, String)>) {
    let empty = RuleTable::empty();
    let (pre, post) = (records_of(FRIEND_PRE, &empty), records_of(FRIEND_POST, &empty));
    let r =
        resolve_with(&read(text).unwrap(), &pre, &post, facts).unwrap_or_else(|e| panic!("{e}"));
    let with = named_findings(
        &digest_of(FRIEND_PRE, &empty),
        &digest_of(FRIEND_POST, &r.rules),
        &Exemptions::none(),
    );
    (r.rules, with.into_iter().filter(|(k, _)| real(*k)).collect())
}

// `docs/wp/WP-071.md` "Added after the review of WP-103" (the rules suite's
// `kinds/function-first-declared-as-friend`): `relocate f(int) => :: g`
// alone writes the friend declaration's rule too, and verifies. The pair:
// the same line without the second rule (no facts) is a mismatch, `A`
// changed; the suite's two lines give the same table, in either order.
// A friend defined in the template is no undefined friend (it is followed).
#[test]
fn s2_3_undefined_friend_gets_its_rule() {
    let f = with_input(FRIEND_PRE, |i| facts(i, slip_digest::ReadOnly::NO_FILE));
    assert_eq!(f.undefined_friends.len(), 1, "{f:?}");
    assert!(f.dependency.is_empty());
    let (table, real_findings) = friend_case("relocate f(int) => :: g\n", &f);
    assert_eq!(table.rules().len(), 2, "{table:?}");
    assert_eq!(real_findings, [], "with the friend's rule");
    let (one, without) = friend_case("relocate f(int) => :: g\n", &Facts::default());
    assert_eq!(one.rules().len(), 1);
    assert!(without.iter().any(|(_, n)| n.starts_with('A')), "{without:?}");
    let both = "relocate f(int) => :: g\nrelocate A::friend f(int) => A :: g\n";
    let reversed = "relocate A::friend f(int) => A :: g\nrelocate f(int) => :: g\n";
    for text in [both, reversed] {
        assert_eq!(friend_case(text, &f).0, table, "{text}");
        assert_eq!(friend_case(text, &Facts::default()).0, table, "{text}");
    }
    // `=` where it is: a rule that changes nothing, refused (WP-111 review
    // F1). With the name kept the friend would need no rule.
    let empty = RuleTable::empty();
    let (pre, post) = (records_of(FRIEND_PRE, &empty), records_of(FRIEND_POST, &empty));
    let e = resolve_with(&read("relocate f(int) => :: =\n").unwrap(), &pre, &post, &f).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused, "{e}");
    let defined = "template <class T> struct S { friend int f(int) { return 1; } };\nint f(int);\nS<int> s;\nint u() { return f(1); }\n";
    let f = with_input(defined, |i| facts(i, slip_digest::ReadOnly::NO_FILE));
    assert!(f.undefined_friends.is_empty(), "{f:?}");
}

// WP-111 review, mutant C11, and the friend rule of a function in a
// namespace (which matched no friend record before: their names are
// qualified, `n::A::friend n::f(int)`). Renaming `n::f` gives a rule for
// `n::A`'s friend declaration. `m::B`'s unqualified friend befriends
// `m::f`, another function, and gets none: its record's name says so. (C11,
// the class's nearest namespace not checked, survives this test: with the
// record's qualified name matched, an undefined friend named `n::f` is
// one an unqualified friend declaration in a class of `n` made, and
// `m::B`'s qualified friend of `n::f` is no undefined friend:
// `spec/landed/verify/WP-111.md` §6.)
#[test]
fn s2_3_undefined_friend_of_another_namespace() {
    let side = |f: &str| {
        format!(
            "namespace n {{ int {f}(int); template <class T> struct A {{ friend int {f}(int); }}; int {f}(int) {{ return 1; }} A<int> a; }}\n\
             namespace m {{ int f(int); template <class T> struct B {{ friend int f(int); friend int n::{f}(int); }}; int f(int) {{ return 2; }} B<int> b; }}\n"
        )
    };
    let (pre, post) = (side("f"), side("g"));
    let f = with_input(&pre, |i| facts(i, slip_digest::ReadOnly::NO_FILE));
    let empty = RuleTable::empty();
    let pre_r = records_of(&pre, &empty);
    let friends: Vec<&str> = pre_r
        .iter()
        .filter(|r| f.undefined_friends.contains(&r.id))
        .map(|r| r.name.as_str())
        .collect();
    assert!(friends.contains(&"n::A::friend n::f(int)"), "{friends:?}");
    assert!(friends.contains(&"m::B::friend m::f(int)"), "{friends:?}");
    let r = resolve_with(
        &read("relocate n::f(int) => n :: g\n").unwrap(),
        &pre_r,
        &records_of(&post, &empty),
        &f,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let rules = r.rules.rules();
    assert_eq!(rules.len(), 2, "{rules:?}");
    let a = pre_r.iter().find(|r| r.name == "n::A").unwrap();
    assert!(rules.iter().any(|x| x.to_parent == Parent::Unit(a.id)), "{rules:?}");
}

// WP-111 review, mutants C7 and C10: a friend's class whose namespace
// another line merges onto (`x => :: n`: every post-image member of `n`,
// the class too, maps into `x`). The friend rule's parent is the class
// mapped under the lines above (C7: the table built again for it), and a
// later line that maps a level of the class's chain is `Order` (C10: the
// class's levels are probes).
#[test]
fn s2_3_friend_class_in_a_merged_namespace() {
    let pre = "namespace x { int k; }\nnamespace p { }\n\
               namespace n { template <class T> struct A { friend int f(int); }; int f(int) { return 1; } A<int> a; }\n";
    let post_root = "int g(int) { return 1; }\nnamespace p { }\n\
                     namespace n { template <class T> struct A { friend int g(int); }; A<int> a; int k; }\n";
    let post_p = "namespace p { int g(int) { return 1; } }\n\
                  namespace n { template <class T> struct A { friend int g(int); }; A<int> a; int k; }\n";
    let facts_of = with_input(pre, |i| facts(i, slip_digest::ReadOnly::NO_FILE));
    assert_eq!(facts_of.undefined_friends.len(), 1, "{facts_of:?}");
    let empty = RuleTable::empty();
    let pre_r = records_of(pre, &empty);
    let class_a = pre_r.iter().find(|r| r.name == "n::A").unwrap();
    // C7: the merge above, then the rename with no new parent.
    let post_r = records_of(post_root, &empty);
    let resolved = resolve_with(
        &read("relocate x => :: n\nrelocate n::f(int) => :: g\n").unwrap(),
        &pre_r,
        &post_r,
        &facts_of,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let rules = resolved.rules.rules();
    let friend =
        rules.iter().find(|x| x.to_parent == Parent::Unit(class_a.id)).expect("a friend rule");
    let key_of = |name: &str| post_r.iter().find(|x| x.name == name).unwrap().key.clone().unwrap();
    let ns = resolved.rules.map(key_of("n"));
    let class = resolved.rules.map(Key { parent: Parent::Unit(ns.id()), ..key_of("n::A") });
    assert_eq!(friend.parent, Parent::Unit(class.id()), "the class as the merge maps it");
    // C10: the merge below the line that looked the class up.
    let order = resolve_with(
        &read("relocate n::f(int) => p :: g\nrelocate x => :: n\n").unwrap(),
        &pre_r,
        &records_of(post_p, &empty),
        &facts_of,
    )
    .unwrap_err();
    assert_eq!((order.line, order.kind), (2, ErrorKind::Order), "{order}");
}

// `Facts::dependency` over a parse: every entity of a read-only file (here
// every file) is one, an owned file's none; `merge` is the union.
#[test]
fn facts_of_a_parse() {
    let src = "namespace n { struct S {}; int f(int); }\n";
    let all = with_input(src, |i| facts(i, slip_digest::ReadOnly::EVERY_FILE));
    let none = with_input(src, |i| facts(i, slip_digest::ReadOnly::NO_FILE));
    assert!(none.dependency.is_empty());
    let recs = records_of(src, &RuleTable::empty());
    for name in ["n", "n::S", "n::f(int)"] {
        let r = recs.iter().find(|r| r.name == name).unwrap();
        assert!(all.dependency.contains(&r.id), "{name}");
    }
    let mut m = none.clone();
    m.merge(all.clone());
    assert_eq!(m, all);
}

// ---------------------------------------------------------------------------
// WP-144 (PR 2b): `existing` lines, errors, and end-to-end verification loop

fn local_rec(key: &Key, name: &str, files: &[&str]) -> Record {
    Record {
        local: true,
        files: files.iter().map(|s| s.as_bytes().to_vec()).collect(),
        ..rec(key, name)
    }
}

struct ExistingFixture {
    pre: Vec<Record>,
    post: Vec<Record>,
    facts: Facts,
    x: Key,
    newlib: Key,
    helper: Key,
}

fn existing_fixture() -> ExistingFixture {
    let legacy = key(KeyKind::Namespace, Parent::Root, ident("legacy"), None);
    let acme = key(KeyKind::Namespace, Parent::Root, ident("acme"), None);
    let newlib = key(KeyKind::Namespace, Parent::Unit(acme.id()), ident("newlib"), None);
    let sub = key(KeyKind::Namespace, Parent::Unit(acme.id()), ident("sub"), None);
    let old_sub = key(KeyKind::Namespace, Parent::Root, ident("old_sub"), None);
    let modern = key(KeyKind::Namespace, Parent::Root, ident("modern"), None);
    let anon = key(KeyKind::Namespace, Parent::Unit(acme.id()), Name::Anonymous, None);
    let x = key(KeyKind::Function, Parent::Unit(acme.id()), ident("x"), Some(Digest([1; 32])));
    let helper =
        key(KeyKind::Function, Parent::Unit(acme.id()), ident("helper"), Some(Digest([2; 32])));
    let no_file =
        key(KeyKind::Function, Parent::Unit(acme.id()), ident("no_file"), Some(Digest([3; 32])));
    let rel_file =
        key(KeyKind::Function, Parent::Unit(acme.id()), ident("rel_file"), Some(Digest([4; 32])));
    let amb_fn =
        key(KeyKind::Function, Parent::Unit(acme.id()), ident("amb"), Some(Digest([5; 32])));
    let amb_var = key(KeyKind::Variable, Parent::Unit(acme.id()), ident("amb"), None);
    let dep_fn =
        key(KeyKind::Function, Parent::Unit(acme.id()), ident("dep"), Some(Digest([6; 32])));
    let dep_ns = key(KeyKind::Namespace, Parent::Unit(acme.id()), ident("dep_ns"), None);
    let c_rebuilt =
        key(KeyKind::Function, Parent::CLinkage, ident("c_rebuilt"), Some(Digest([7; 32])));
    let fallback = Record {
        id: Digest([0xfe; 32]),
        key: None,
        kind: KeyKind::Friend,
        class: GroupClass::Declared,
        name: "acme::fb".into(),
        indeterminate: true,
        local: false,
        files: Vec::new(),
        tu_local: false,
        unit_id: Some(Digest([0xfe; 32])),
        unit_file: None,
        designator: None,
    };
    let pre = vec![
        rec(&legacy, "legacy"),
        rec(&acme, "acme"),
        rec(&newlib, "acme::newlib"),
        rec(&sub, "acme::sub"),
        rec(&old_sub, "old_sub"),
        rec(&modern, "modern"),
        rec(&anon, "acme::(anonymous namespace)"),
        rec(&x, "acme::x(int)"),
        local_rec(&helper, "acme::helper()", &["/s/a.cpp", "/s/h.h"]),
        local_rec(&helper, "acme::helper()", &["/s/b.cpp", "/s/h.h"]),
        local_rec(&no_file, "acme::no_file()", &[]),
        local_rec(&rel_file, "acme::rel_file()", &["rel.cpp"]),
        rec(&amb_fn, "acme::amb"),
        rec(&amb_var, "acme::amb"),
        rec(&dep_fn, "acme::dep()"),
        rec(&dep_ns, "acme::dep_ns"),
        rec(&c_rebuilt, "acme::c_rebuilt()"),
        fallback,
    ];
    let post = vec![rec(&acme, "acme"), rec(&sub, "acme::sub"), rec(&modern, "modern")];
    let facts = Facts {
        dependency: [dep_fn.id(), dep_ns.id(), c_rebuilt.id()].into_iter().collect(),
        c_linkage_rebuilt: [c_rebuilt.id()].into_iter().collect(),
        ..Facts::default()
    };
    ExistingFixture { pre, post, facts, x, newlib, helper }
}

// WP-144: `existing` resolves program-wide entities and whole namespaces
// into `Declared::existing`, and local entities (with files merged across
// multiple pre-image records) into `Declared::existing_local`.
#[test]
fn wp144_existing_resolution_and_errors() {
    let f = existing_fixture();
    let go = |text: &str| resolve_with(&read(text).unwrap(), &f.pre, &f.post, &f.facts);

    let ok_a = "relocate legacy => :: acme\nexisting acme::x(int)\nexisting acme::newlib\nexisting acme::helper()\n";
    let ok_b = "existing acme::helper()\nexisting acme::newlib\nexisting acme::x(int)\nrelocate legacy => :: acme\n";
    let (ra, rb) = (go(ok_a).unwrap(), go(ok_b).unwrap());
    assert_eq!(ra, rb);
    let mut want_existing = vec![f.x.id(), f.newlib.id()];
    want_existing.sort_unstable();
    assert_eq!(ra.existing, want_existing);
    assert_eq!(
        ra.existing_local,
        vec![
            ExistingLocal { key: f.helper.id(), file: b"/s/a.cpp".to_vec() },
            ExistingLocal { key: f.helper.id(), file: b"/s/b.cpp".to_vec() },
            ExistingLocal { key: f.helper.id(), file: b"/s/h.h".to_vec() },
        ]
    );
    let d = finish(&read(ok_a).unwrap(), ra, &[]).unwrap();
    assert_eq!((d.existing(), d.existing_local().len()), (want_existing.as_slice(), 3));

    // `DependencyEntity`: non-namespace and C-linkage-in-rebuilt.
    for text in [
        "relocate legacy => :: acme\nexisting acme::dep()\n",
        "relocate legacy => :: acme\nexisting acme::c_rebuilt()\n",
    ] {
        let e = go(text).unwrap_err();
        assert_eq!((e.line, e.kind), (2, ErrorKind::DependencyEntity), "{text}: {e}");
    }

    // M1: a dep-opened named namespace IS accepted in `existing` (lists its owned part).
    let dep_ns_ok =
        go("relocate legacy => :: acme\nexisting acme::dep_ns\n").expect("dep-opened ns allowed");
    assert_eq!(dep_ns_ok.existing.len(), 1);

    // `Refused`: target namespace (after, before, nested, chained), unnamed,
    // without a namespace rule, local in no file or non-canonical path.
    for (text, line) in [
        ("relocate legacy => :: acme\nexisting acme\nchanged nothing\n", 2),
        ("existing acme\nrelocate legacy => :: acme\nchanged nothing\n", 1),
        ("relocate legacy => :: acme\nrelocate old_sub => acme :: sub\nexisting acme::sub\n", 3),
        ("relocate legacy => :: acme\nrelocate acme => :: modern\nexisting modern\n", 3),
        ("relocate legacy => :: acme\nrelocate acme => :: modern\nexisting acme\n", 3),
        ("relocate legacy => :: acme\nexisting acme::(anonymous namespace)\n", 2),
        ("existing acme::x(int)\n", 1),
        ("relocate acme::x(int) => :: y\nexisting acme::newlib\n", 2),
        ("relocate legacy => :: acme\nexisting acme::no_file()\n", 2),
        ("relocate legacy => :: acme\nexisting acme::rel_file()\n", 2),
    ] {
        let e = go(text).unwrap_err();
        assert_eq!((e.line, e.kind), (line, ErrorKind::Refused), "{text}: {e}");
    }

    // `Duplicate`: program-wide, whole namespace, and local.
    for text in [
        "relocate legacy => :: acme\nexisting acme::x(int)\nexisting acme::x(int)\n",
        "relocate legacy => :: acme\nexisting acme::newlib\nexisting acme::newlib\n",
        "relocate legacy => :: acme\nexisting acme::helper()\nexisting acme::helper()\n",
    ] {
        let e = go(text).unwrap_err();
        assert_eq!((e.line, e.kind), (3, ErrorKind::Duplicate), "{text}: {e}");
    }

    // `NoUnit`, `Ambiguous`, `Fallback`.
    for (text, kind) in [
        ("relocate legacy => :: acme\nexisting acme::missing()\n", ErrorKind::NoUnit),
        ("relocate legacy => :: acme\nexisting acme::amb\n", ErrorKind::Ambiguous),
        ("relocate legacy => :: acme\nexisting acme::fb\n", ErrorKind::Fallback),
    ] {
        let e = go(text).unwrap_err();
        assert_eq!((e.line, e.kind), (2, kind), "{text}: {e}");
    }
}

fn pr2c_fixture() -> (Vec<Record>, Vec<Record>, Key, Key, Key) {
    let legacy = key(KeyKind::Namespace, Parent::Root, ident("legacy"), None);
    let legacy2 = key(KeyKind::Namespace, Parent::Root, ident("legacy2"), None);
    let other = key(KeyKind::Namespace, Parent::Root, ident("other"), None);
    let acme = key(KeyKind::Namespace, Parent::Root, ident("acme"), None);
    let mid = key(KeyKind::Namespace, Parent::Unit(acme.id()), ident("mid"), None);
    let newlib = key(KeyKind::Namespace, Parent::Unit(acme.id()), ident("newlib"), None);
    let sub = key(KeyKind::Namespace, Parent::Unit(acme.id()), ident("sub"), None);
    let old_sub = key(KeyKind::Namespace, Parent::Root, ident("old_sub"), None);
    let x = key(KeyKind::Function, Parent::Unit(acme.id()), ident("x"), Some(Digest([1; 32])));
    let cls = key(KeyKind::Class, Parent::Unit(acme.id()), ident("C"), None);
    let method = key(KeyKind::Function, Parent::Unit(cls.id()), ident("m"), Some(Digest([2; 32])));
    let field = key(KeyKind::Field, Parent::Unit(cls.id()), ident("v"), None);
    let inner_cls = key(KeyKind::Class, Parent::Unit(cls.id()), ident("Inner"), None);
    let enum_t = key(KeyKind::Enumeration, Parent::Unit(acme.id()), ident("E"), None);
    let enumerator = key(KeyKind::Enumerator, Parent::Unit(enum_t.id()), ident("A"), None);
    let anon_union_field = key(KeyKind::Field, Parent::Unit(acme.id()), ident("au"), None);
    let glob = key(KeyKind::Function, Parent::Root, ident("glob"), Some(Digest([5; 32])));
    let c_fn = key(KeyKind::Function, Parent::CLinkage, ident("cf"), None);
    let builtin = key(KeyKind::Alias, Parent::Builtin, ident("__builtin_va_list"), None);
    let order = key(KeyKind::Order, Parent::Root, Name::Order, None);
    let mixed =
        key(KeyKind::Function, Parent::Unit(acme.id()), ident("mixed"), Some(Digest([3; 32])));
    let later_no_file = key(
        KeyKind::Function,
        Parent::Unit(acme.id()),
        ident("later_no_file"),
        Some(Digest([4; 32])),
    );
    let acme_old = key(KeyKind::Namespace, Parent::Unit(acme.id()), ident("old"), None);
    let legacy_g =
        key(KeyKind::Function, Parent::Unit(legacy.id()), ident("g"), Some(Digest([6; 32])));
    // SF-A: a class member whose key parent has no record in `pre` (as with a
    // function-local `static union`'s implicit constructor).
    let orphan_local_ctor = key(
        KeyKind::Function,
        Parent::Unit(Digest([0xaa; 32])),
        Name::Constructor,
        Some(Digest([7; 32])),
    );
    let pre = vec![
        rec(&legacy, "legacy"),
        rec(&legacy2, "legacy2"),
        rec(&other, "other"),
        rec(&acme, "acme"),
        rec(&mid, "acme::mid"),
        rec(&newlib, "acme::newlib"),
        rec(&sub, "acme::sub"),
        rec(&old_sub, "old_sub"),
        rec(&acme_old, "acme::old"),
        rec(&legacy_g, "legacy::g()"),
        rec(&x, "acme::x(int)"),
        rec(&cls, "acme::C"),
        rec(&method, "acme::C::m()"),
        rec(&field, "acme::C::v"),
        rec(&inner_cls, "acme::C::Inner"),
        rec(&enum_t, "acme::E"),
        rec(&enumerator, "acme::E::A"),
        rec(&anon_union_field, "acme::au"),
        rec(&orphan_local_ctor, "acme::f()::local(0)::(anonymous union)()"),
        rec(&glob, "glob()"),
        rec(&c_fn, "acme::cf()"),
        rec(&builtin, "__builtin_va_list"),
        rec(&order, "<order>"),
        // S-C: mixed local + program-wide records with one key.
        local_rec(&mixed, "acme::mixed()", &["/s/a.cpp"]),
        rec(&mixed, "acme::mixed()"),
        // D10: first local record has valid file, later local record has empty `files`.
        local_rec(&later_no_file, "acme::later_no_file()", &["/s/a.cpp"]),
        local_rec(&later_no_file, "acme::later_no_file()", &[]),
    ];
    let post_only_mid = key(KeyKind::Namespace, Parent::Unit(acme.id()), ident("post_mid"), None);
    let post = vec![
        rec(&acme, "acme"),
        rec(&mid, "acme::mid"),
        rec(&newlib, "acme::newlib"),
        rec(&post_only_mid, "acme::post_mid"),
        rec(&sub, "acme::sub"),
        rec(&other, "other"),
    ];
    (pre, post, cls, enum_t, anon_union_field)
}

// WP-144 (PR 2c + FR1): S-A (ancestor of rule target refused, rule moving OUT
// of listed namespace accepted), S-B (first error in file order), S-C (mixed
// local / program-wide key across units), D10 (empty `files` on a later local
// record), MF1 (namespace-scope anonymous union field accepted), P5/R5/SF1
// (`existing` refused on class members, enumerators, Root, CLinkage, Builtin).
#[test]
fn wp144_pr2c_existing_followups() {
    let (pre, post, cls, enum_t, anon_union_field) = pr2c_fixture();
    let go = |text: &str| resolve(&read(text).unwrap(), &pre, &post);

    // S-A: refuse `existing` when a rule's target (or its target parent chain)
    // lands in the listed namespace, in either line order (including SA4).
    for (text, line) in [
        ("relocate legacy => acme :: inner\nexisting acme\n", 2),
        ("existing acme\nrelocate legacy => acme :: inner\n", 1),
        ("relocate legacy => acme::mid :: inner\nexisting acme\n", 2),
        ("relocate legacy => acme::mid :: inner\nexisting acme::mid\n", 2),
        ("relocate legacy => acme::post_mid :: inner\nexisting acme\n", 2),
        (
            "relocate legacy => :: acme\nrelocate legacy2 => acme::newlib :: sub\nexisting acme::newlib\n",
            3,
        ),
        (
            "existing acme::newlib\nrelocate legacy => :: acme\nrelocate legacy2 => acme::newlib :: sub\n",
            1,
        ),
    ] {
        let e = go(text).unwrap_err();
        assert_eq!((e.line, e.kind), (line, ErrorKind::Refused), "S-A: {text}: {e}");
        assert!(e.detail.contains("encloses a rule's target"), "S-A message: {e}");
    }
    // Sibling, unrelated, and MF2 (rule moving OUT of listed namespace, SA5b)
    // are accepted.
    for text in [
        "relocate legacy => acme :: inner\nexisting acme::newlib\n",
        "relocate legacy => acme :: inner\nexisting other\n",
        "relocate legacy => :: other\nrelocate acme::old => :: moved\nexisting acme\n",
        "existing acme\nrelocate legacy => :: other\nrelocate acme::old => :: moved\n",
    ] {
        let r = go(text).unwrap_or_else(|e| panic!("S-A accepted: {text}: {e}"));
        assert_eq!(r.existing.len(), 1, "{text}");
    }

    // S-B: errors are reported first in file order across all checks.
    for (text, line, kind) in [
        // Line 1 `existing acme` fails via line 3, beating line 2 `NoUnit`.
        ("existing acme\nchanged nothing\nrelocate legacy => :: acme\n", 1, ErrorKind::Refused),
        // Line 1 `existing` without a namespace rule beats line 2 `NoUnit`.
        ("existing acme::x(int)\nchanged nothing\n", 1, ErrorKind::Refused),
        // Line 1 `existing acme::sub` fails via line 4, beating line 2 `existing acme` via line 3.
        (
            "existing acme::sub\nexisting acme\nrelocate legacy => :: acme\nrelocate old_sub => acme :: sub\n",
            1,
            ErrorKind::Refused,
        ),
        // Earlier `NoUnit` on line 1 still beats line 2 `Refused`.
        ("changed nothing\nexisting acme\nrelocate legacy => :: acme\n", 1, ErrorKind::NoUnit),
    ] {
        let e = go(text).unwrap_err();
        assert_eq!((e.line, e.kind), (line, kind), "S-B: {text}: {e}");
    }

    // S-C: mixed local / program-wide key is refused with the true reason
    // (not the untrue "in no file" message), in either record order.
    let e = go("relocate legacy => :: acme\nexisting acme::mixed()\n").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "S-C: {e}");
    assert!(
        e.detail.contains("local")
            && e.detail.contains("program-wide")
            && !e.detail.contains("in no file"),
        "S-C untrue message: {e}"
    );
    let mut rev_pre = pre.clone();
    rev_pre.reverse();
    let e_rev = resolve(
        &read("relocate legacy => :: acme\nexisting acme::mixed()\n").unwrap(),
        &rev_pre,
        &post,
    )
    .unwrap_err();
    assert_eq!((e_rev.line, e_rev.kind), (2, ErrorKind::Refused), "S-C rev: {e_rev}");
    assert!(
        e_rev.detail.contains("local") && e_rev.detail.contains("program-wide"),
        "S-C rev message: {e_rev}"
    );

    // D10: empty `files` on a later local record (not the first) is refused.
    let e = go("relocate legacy => :: acme\nexisting acme::later_no_file()\n").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "D10: {e}");
    assert!(e.detail.contains("in no file"), "D10 message: {e}");

    // P5 / R5 / SF-A: `existing` on a non-namespace parent (class member,
    // enumerator, or missing parent record such as a function-local union's
    // implicit constructor) is refused; the enclosing class/enum and a
    // namespace-scope anonymous union field (MF1) are accepted.
    for text in [
        "relocate legacy => :: acme\nexisting acme::C::m()\n",
        "relocate legacy => :: acme\nexisting acme::C::v\n",
        "relocate legacy => :: acme\nexisting acme::C::Inner\n",
        "relocate legacy => :: acme\nexisting acme::E::A\n",
        "relocate legacy => :: acme\nexisting acme::f()::local(0)::(anonymous union)()\n",
    ] {
        let e = go(text).unwrap_err();
        assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "P5/R5/SF-A: {text}: {e}");
        assert!(e.detail.contains("not a direct member of a namespace"), "P5/R5/SF-A msg: {e}");
    }
    let ok_cls = go("relocate legacy => :: acme\nexisting acme::C\n").expect("class in ns allowed");
    assert_eq!(ok_cls.existing, vec![cls.id()]);
    let ok_enum = go("relocate legacy => :: acme\nexisting acme::E\n").expect("enum in ns allowed");
    assert_eq!(ok_enum.existing, vec![enum_t.id()]);
    let ok_au =
        go("relocate legacy => :: acme\nexisting acme::au\n").expect("anon union field allowed");
    assert_eq!(ok_au.existing, vec![anon_union_field.id()]);

    // SF1 / N4: `Root`, `<order>`, `CLinkage`, and `Builtin` parents are
    // refused with truthful messages (the walk never asks `existing` about them).
    for (text, want) in [
        ("relocate legacy => :: acme\nexisting glob()\n", "global scope"),
        ("relocate legacy => :: acme\nexisting <order>\n", "order unit"),
        ("relocate legacy => :: acme\nexisting acme::cf()\n", "C language linkage"),
        ("relocate legacy => :: acme\nexisting __builtin_va_list\n", "builtin"),
    ] {
        let e = go(text).unwrap_err();
        assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "SF1: {text}: {e}");
        assert!(
            e.detail.contains(want) && !e.detail.contains("enclosing namespace member"),
            "SF1 message ({want}): {e}"
        );
    }
}

// WP-144 PR 2c SF-B (kills M3e): a non-namespace entity `relocate` whose target
// lies under a listed `existing` namespace is refused in both line orders.
#[test]
fn existing_refuses_entity_relocate_into_listed_namespace() {
    let (pre, post, _, _, _) = pr2c_fixture();
    let go = |text: &str| resolve(&read(text).unwrap(), &pre, &post);
    for (text, line) in [
        (
            "relocate legacy => :: other\nrelocate legacy::g() => acme::newlib :: g\nexisting acme::newlib\n",
            3,
        ),
        (
            "existing acme::newlib\nrelocate legacy => :: other\nrelocate legacy::g() => acme::newlib :: g\n",
            1,
        ),
        (
            "relocate legacy => :: other\nrelocate legacy::g() => acme::newlib :: g\nexisting acme\n",
            3,
        ),
        (
            "existing acme\nrelocate legacy => :: other\nrelocate legacy::g() => acme::newlib :: g\n",
            1,
        ),
    ] {
        let e = go(text).unwrap_err();
        assert_eq!((e.line, e.kind), (line, ErrorKind::Refused), "SF-B: {text}: {e}");
        assert!(e.detail.contains("encloses a rule's target"), "SF-B message: {e}");
    }
}

/// Parses multi-file snippet with canonical absolute `/case/<name>` subject
/// paths and runs `f` on the walk stack.
fn with_files<R: Send>(
    files: &[(&str, &str)],
    main: &str,
    f: impl FnOnce(&Input<'_>) -> R + Send,
) -> R {
    let snippet = slip_kiln::snippet::Snippet { files, main, include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    // With the written-reference table, as every digested parse (WP-156):
    // without it `<order>::<operands>` is `kiln/written-refs-not-recorded`.
    let (r, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> = p
            .sm
            .file_ids()
            .map(|f| p.path(f).map(|s: &str| format!("/case/{s}").into_bytes()).unwrap_or_default())
            .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        let r = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope, || {
                    f(&Input {
                        ast,
                        sm,
                        subject_path: &|file| paths.get(file.index()).cloned().unwrap_or_default(),
                        inclusions: Some(inclusions),
                    })
                })
                .expect("a thread for the walk")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        });
        (r, p.errors)
    })
    .expect("the snippet parses");
    assert_eq!(errors, 0, "{main}");
    r
}

fn digest_files(
    files: &[(&str, &str)],
    main: &str,
    rules: &RuleTable,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
    rule_use: bool,
) -> Output {
    with_files(files, main, |i| {
        slip_digest::digest(
            i,
            &Options {
                rules,
                read_only: slip_digest::ReadOnly::NO_FILE,
                existing,
                existing_local,
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use,
                reach_net: false,
                owned_lists: false,
            },
        )
    })
}

// WP-144 (PR 2b) end-to-end loop: `slip declare` with `relocate` +
// `existing` for a program-wide entity (`acme::x`), a local entity across
// files (`acme::helper()` in `a.h` + `a.cpp`, colliding in name with moved
// `legacy::helper()` in `b.cpp`), and a whole namespace (`acme::newlib`) ->
// `slip_digest` + `compare_groups` finds 0 real findings on both observers
// (and produces findings without `existing`), and `existing_use` marks
// every declared entry matched across the two observers.
#[test]
fn loop_existing_program_wide_local_and_whole_namespace() {
    let header = "namespace acme {\n  int x(int);\n  static int helper();\n  namespace newlib { int k(); }\n}\n";
    let pre_files = [
        ("a.h", header),
        (
            "a.cpp",
            "#include \"a.h\"\n\
             namespace acme {\n  int x(int a) { return a + 1; }\n  static int helper() { return 10; }\n  namespace newlib { int k() { return 20; } }\n}\n\
             namespace legacy { int g(int a) { return a + 2; } }\n\
             int use_a() { return acme::x(1) + acme::helper() + acme::newlib::k() + legacy::g(2); }\n",
        ),
        (
            "b.cpp",
            "namespace legacy {\n  static int helper() { return 30; }\n  int m() { return helper(); }\n}\n",
        ),
    ];
    let post_files = [
        ("a.h", header),
        (
            "a.cpp",
            "#include \"a.h\"\n\
             namespace acme {\n  int x(int a) { return a + 1; }\n  static int helper() { return 10; }\n  namespace newlib { int k() { return 20; } }\n  int g(int a) { return a + 2; }\n}\n\
             int use_a() { return acme::x(1) + acme::helper() + acme::newlib::k() + acme::g(2); }\n",
        ),
        (
            "b.cpp",
            "namespace acme {\n  static int helper() { return 30; }\n  int m() { return helper(); }\n}\n",
        ),
    ];
    let text = "relocate legacy => :: acme\nexisting acme::x(int)\nexisting acme::helper()\nexisting acme::newlib\n";
    let lines = read(text).unwrap();
    let empty = RuleTable::empty();
    let (mut pre_recs, mut pre_facts) = (Vec::new(), Facts::default());
    for main in ["a.cpp", "b.cpp"] {
        let (r, f) = with_files(&pre_files, main, |i| {
            (
                records(i, &empty, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records"),
                facts(i, slip_digest::ReadOnly::NO_FILE),
            )
        });
        pre_recs.extend(r);
        pre_facts.merge(f);
    }
    let resolved =
        resolve_with(&lines, &pre_recs, &[], &pre_facts).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((resolved.existing.len(), resolved.existing_local.len()), (2, 2), "{resolved:#?}");
    let local_files: Vec<&[u8]> =
        resolved.existing_local.iter().map(|e| e.file.as_slice()).collect();
    assert_eq!(local_files, vec![b"/case/a.cpp".as_slice(), b"/case/a.h".as_slice()]);
    let declared = finish(&lines, resolved, &[]).unwrap();
    let owned = slip_model::transform::Ownership {
        owned: vec![b"/case".to_vec()],
        readonly: vec![],
        rebuilt: vec![],
    };
    let roundtripped = Declared::from_bytes(&declared.clone().with_files(Some(owned)).to_bytes())
        .expect("DECL v4");
    assert_eq!(roundtripped.existing(), declared.existing());
    assert_eq!(roundtripped.existing_local(), declared.existing_local());

    let mut matched_existing = std::collections::BTreeSet::new();
    let mut matched_local = std::collections::BTreeSet::new();
    for main in ["a.cpp", "b.cpp"] {
        let pre_out = digest_files(&pre_files, main, &empty, &[], &[], false);
        let post_with = digest_files(
            &post_files,
            main,
            declared.rules(),
            declared.existing(),
            declared.existing_local(),
            true,
        );
        let with = named_findings(&pre_out, &post_with, &Exemptions::from_declared(&declared));
        assert!(with.is_empty(), "{main}: with existing: {with:?}");
        if main == "a.cpp" {
            let post_without = digest_files(&post_files, main, declared.rules(), &[], &[], true);
            let without = named_findings(&pre_out, &post_without, &Exemptions::none());
            assert!(without.iter().any(|(k, _)| real(*k)), "without existing: {without:?}");
        }
        matched_existing.extend(post_with.existing_use.existing);
        matched_local.extend(post_with.existing_use.local);
    }
    assert_eq!(matched_existing.into_iter().collect::<Vec<_>>(), vec![0, 1]);
    assert_eq!(matched_local.into_iter().collect::<Vec<_>>(), vec![0, 1]);
}

// WP-144 PR 2c FR1 (MF1 + SF1 + R5): members of a namespace-scope anonymous
// union (`KeyKind::Field` with namespace parent `acme`) are accepted by
// `declare` and verify EQUAL end-to-end with every declared entry used,
// whereas class fields, enumerators, global-scope entities, `<order>`, and
// owned `extern "C"` functions are refused with truthful messages.
#[test]
fn existing_anon_union_member_accepted_and_verifies_equal() {
    let pre_src = "namespace acme {\n\
                     static union { int au; int bu; };\n\
                     int a() { return au; }\n\
                     struct C { int v; };\n\
                     enum class E { A };\n\
                     extern \"C\" int cf();\n\
                   }\n\
                   int glob();\n\
                   namespace legacy { int g() { return 1; } }\n\
                   int u() { return legacy::g() + acme::a(); }\n";
    let post_src = "namespace acme {\n\
                      static union { int au; int bu; };\n\
                      int a() { return au; }\n\
                      struct C { int v; };\n\
                      enum class E { A };\n\
                      extern \"C\" int cf();\n\
                      int g() { return 1; }\n\
                    }\n\
                    int glob();\n\
                    int u() { return acme::g() + acme::a(); }\n";
    let pre_files = [("t.cpp", pre_src)];
    let post_files = [("t.cpp", post_src)];
    let empty = RuleTable::empty();
    let (pre_recs, pre_facts) = with_files(&pre_files, "t.cpp", |i| {
        (
            records(i, &empty, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records"),
            facts(i, slip_digest::ReadOnly::NO_FILE),
        )
    });
    let post_recs = with_files(&post_files, "t.cpp", |i| {
        records(i, &empty, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records")
    });

    // MF1: listing `acme::au` and `acme::bu` alongside the union, object,
    // class, enum, and `a()` is accepted and verifies EQUAL with all entries used.
    let base = "relocate legacy => :: acme\n\
                existing acme::a()\n\
                existing acme::C\n\
                existing acme::E\n\
                existing acme::(anonymous union for au)\n\
                existing acme::(object of (anonymous union for au))\n";
    let full = format!("{base}existing acme::au\nexisting acme::bu\n");
    let lines = read(&full).unwrap();
    let resolved = resolve_with(&lines, &pre_recs, &post_recs, &pre_facts)
        .unwrap_or_else(|e| panic!("MF1 declare failed: {e}"));
    let declared = finish(&lines, resolved, &[]).unwrap();
    let pre_out = digest_files(&pre_files, "t.cpp", &empty, &[], &[], false);
    let post_out = digest_files(
        &post_files,
        "t.cpp",
        declared.rules(),
        declared.existing(),
        declared.existing_local(),
        true,
    );
    let findings = named_findings(&pre_out, &post_out, &Exemptions::from_declared(&declared));
    assert!(findings.is_empty(), "MF1 should verify EQUAL: {findings:?}");
    assert_eq!(post_out.existing_use.existing.len(), declared.existing().len());
    assert_eq!(post_out.existing_use.local.len(), declared.existing_local().len());

    // Control: without `acme::au` and `acme::bu`, real findings remain.
    let base_lines = read(base).unwrap();
    let base_res = resolve_with(&base_lines, &pre_recs, &post_recs, &pre_facts).unwrap();
    let base_decl = finish(&base_lines, base_res, &[]).unwrap();
    let post_base = digest_files(
        &post_files,
        "t.cpp",
        base_decl.rules(),
        base_decl.existing(),
        base_decl.existing_local(),
        true,
    );
    let base_findings =
        named_findings(&pre_out, &post_base, &Exemptions::from_declared(&base_decl));
    assert!(base_findings.iter().any(|(k, _)| real(*k)), "control should fail: {base_findings:?}");

    // Real C++ checks for P5 (class field), R5 (enumerator), SF1 (Root / CLinkage), N4 (`<order>`).
    for (line_text, want) in [
        ("existing acme::C::v", "not a direct member of a namespace"),
        ("existing acme::E::A", "not a direct member of a namespace"),
        ("existing glob()", "global scope"),
        ("existing <order>", "order unit"),
        ("existing acme::cf()", "C language linkage"),
    ] {
        let txt = format!("relocate legacy => :: acme\n{line_text}\n");
        let e = resolve_with(&read(&txt).unwrap(), &pre_recs, &post_recs, &pre_facts).unwrap_err();
        assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "{line_text}: {e}");
        assert!(e.detail.contains(want), "{line_text} msg ({want}): {e}");
    }
}

// WP-144 PR 2c SF-A (real C++): a function-local `static union`'s implicit
// constructor has `Parent::Unit(pid)` with no pre-image record; P5 refuses
// listing it in `existing` while listing its enclosing function `acme::f()`
// verifies EQUAL.
#[test]
fn existing_refuses_function_local_union_implicit_ctor() {
    let empty = RuleTable::empty();
    let fl_pre = "namespace acme { int f() { static union { int lu; int lv; }; return lu; } }\n\
                  namespace legacy { int g() { return 1; } }\n\
                  int u() { return legacy::g() + acme::f(); }\n";
    let fl_post = "namespace acme { int f() { static union { int lu; int lv; }; return lu; } int g() { return 1; } }\n\
                   int u() { return acme::g() + acme::f(); }\n";
    let fl_pre_files = [("t.cpp", fl_pre)];
    let fl_post_files = [("t.cpp", fl_post)];
    let (fl_pre_recs, fl_pre_facts) = with_files(&fl_pre_files, "t.cpp", |i| {
        (
            records(i, &empty, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records"),
            facts(i, slip_digest::ReadOnly::NO_FILE),
        )
    });
    let fl_post_recs = with_files(&fl_post_files, "t.cpp", |i| {
        records(i, &empty, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records")
    });
    let ctor_rec = fl_pre_recs
        .iter()
        .find(|r| r.name == "acme::f()::local(0)::(anonymous union)()")
        .expect("function-local static union implicit ctor record");
    let Parent::Unit(ctor_parent) = ctor_rec.key.as_ref().expect("key").parent else {
        panic!("expected Parent::Unit on local union implicit ctor");
    };
    assert!(
        !fl_pre_recs.iter().any(|r| r.id == ctor_parent),
        "local union parent has no pre-image record (SF-A)"
    );
    let fl_bad = "relocate legacy => :: acme\nexisting acme::f()::local(0)::(anonymous union)()\n";
    let e = resolve_with(&read(fl_bad).unwrap(), &fl_pre_recs, &fl_post_recs, &fl_pre_facts)
        .unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::Refused), "SF-A real C++: {e}");
    assert!(e.detail.contains("not a direct member of a namespace"), "SF-A msg: {e}");
    let fl_ok_lines = read("relocate legacy => :: acme\nexisting acme::f()\n").unwrap();
    let fl_ok_res = resolve_with(&fl_ok_lines, &fl_pre_recs, &fl_post_recs, &fl_pre_facts).unwrap();
    let fl_decl = finish(&fl_ok_lines, fl_ok_res, &[]).unwrap();
    let fl_pre_out = digest_files(&fl_pre_files, "t.cpp", &empty, &[], &[], false);
    let fl_post_out = digest_files(
        &fl_post_files,
        "t.cpp",
        fl_decl.rules(),
        fl_decl.existing(),
        fl_decl.existing_local(),
        true,
    );
    let fl_findings =
        named_findings(&fl_pre_out, &fl_post_out, &Exemptions::from_declared(&fl_decl));
    assert!(fl_findings.is_empty(), "SF-A enclosing fn verifies EQUAL: {fl_findings:?}");
}

// PR #47 review SF-1 (class "a missing pre-image record reads as fine", the
// `unlisted` sibling of SF-A): `resolve_unlisted` refuses an entity whose key
// parent has no pre-image record, as `existing` does; N-1: `unlisted <order>`
// names the order unit. Kills `resolve_unlisted`'s `is_none_or` -> `is_some_and`.
#[test]
fn unlisted_refuses_function_local_union_implicit_ctor_and_names_the_order_unit() {
    let empty = RuleTable::empty();
    let fl_pre = "namespace acme { int f() { static union { int lu; int lv; }; return lu; } }\n\
                  namespace legacy { int g() { return 1; } }\n\
                  int u() { return legacy::g() + acme::f(); }\n";
    let fl_pre_files = [("t.cpp", fl_pre)];
    let (fl_pre_recs, fl_pre_facts) = with_files(&fl_pre_files, "t.cpp", |i| {
        (
            records(i, &empty, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records"),
            facts(i, slip_digest::ReadOnly::NO_FILE),
        )
    });
    let ctor = "acme::f()::local(0)::(anonymous union)()";
    let ctor_rec = fl_pre_recs.iter().find(|r| r.name == ctor).expect("local union implicit ctor");
    let Parent::Unit(ctor_parent) = ctor_rec.key.as_ref().expect("key").parent else {
        panic!("expected Parent::Unit on local union implicit ctor");
    };
    assert!(!fl_pre_recs.iter().any(|r| r.id == ctor_parent), "parent has no pre-image record");
    for verb in ["existing", "unlisted"] {
        let text = format!("enumerate\nrelocate legacy => :: acme\n{verb} {ctor}\n");
        let e = resolve_with(&read(&text).unwrap(), &fl_pre_recs, &[], &fl_pre_facts).unwrap_err();
        assert_eq!((e.line, e.kind), (3, ErrorKind::Refused), "{verb}: {e}");
        assert!(e.detail.contains("not a direct member of a namespace"), "{verb} msg: {e}");
    }
    // Neighbour: the enclosing namespace member itself is accepted by `unlisted`.
    let ok = "enumerate\nrelocate legacy => :: acme\nunlisted acme::f()\n";
    resolve_with(&read(ok).unwrap(), &fl_pre_recs, &[], &fl_pre_facts).expect("unlisted acme::f()");

    let (pre, post, _, _, _) = pr2c_fixture();
    let e = resolve(
        &read("enumerate\nrelocate legacy => :: acme\nunlisted <order>\n").unwrap(),
        &pre,
        &post,
    )
    .unwrap_err();
    assert_eq!((e.line, e.kind), (3, ErrorKind::Refused), "unlisted <order>: {e}");
    assert!(e.detail.contains("order unit") && !e.detail.contains("global scope"), "N-1 msg: {e}");
}

// WP-144 PR 2c FR1 (MF2): a rule whose matched entity lies under a listed
// `existing` namespace and moves OUT (SA5 and SA5b) is accepted and verifies
// EQUAL end-to-end, while a rule whose target moves INTO the listed namespace
// (SA4) remains refused in both line orders.
#[test]
fn existing_namespace_with_member_moved_out_verifies_equal() {
    let empty = RuleTable::empty();
    let run_equal = |tag: &str, pre_src: &str, post_src: &str, rules_only: &str, ex_line: &str| {
        let pre_files = [("t.cpp", pre_src)];
        let post_files = [("t.cpp", post_src)];
        let (pre_recs, pre_facts) = with_files(&pre_files, "t.cpp", |i| {
            (
                records(i, &empty, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records"),
                facts(i, slip_digest::ReadOnly::NO_FILE),
            )
        });
        let post_recs = with_files(&post_files, "t.cpp", |i| {
            records(i, &empty, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records")
        });
        for full in [format!("{rules_only}{ex_line}\n"), format!("{ex_line}\n{rules_only}")] {
            let lines = read(&full).unwrap();
            let resolved = resolve_with(&lines, &pre_recs, &post_recs, &pre_facts)
                .unwrap_or_else(|e| panic!("{tag} declare failed ({full:?}): {e}"));
            let declared = finish(&lines, resolved, &[]).unwrap();
            let pre_out = digest_files(&pre_files, "t.cpp", &empty, &[], &[], false);
            let post_out = digest_files(
                &post_files,
                "t.cpp",
                declared.rules(),
                declared.existing(),
                declared.existing_local(),
                true,
            );
            let findings =
                named_findings(&pre_out, &post_out, &Exemptions::from_declared(&declared));
            assert!(findings.is_empty(), "{tag} should verify EQUAL: {findings:?}");
            assert_eq!(post_out.existing_use.existing.len(), declared.existing().len(), "{tag}");
        }
    };

    // SA5: `relocate legacy => :: acme`, `relocate acme::newlib::old => :: moved`,
    // `existing acme::newlib`.
    run_equal(
        "SA5",
        "namespace acme { namespace newlib { int x() { return 1; } namespace old { int h() { return 3; } } } }\n\
         namespace legacy { int g() { return 2; } }\n\
         int u() { return acme::newlib::x() + acme::newlib::old::h() + legacy::g(); }\n",
        "namespace acme { namespace newlib { int x() { return 1; } } int g() { return 2; } }\n\
         namespace moved { int h() { return 3; } }\n\
         int u() { return acme::newlib::x() + moved::h() + acme::g(); }\n",
        "relocate legacy => :: acme\nrelocate acme::newlib::old => :: moved\n",
        "existing acme::newlib",
    );

    // SA5b: `relocate legacy => :: other`, `relocate acme::old => :: moved`,
    // `existing acme`.
    run_equal(
        "SA5b",
        "namespace acme { int a() { return 0; } namespace old { int h() { return 3; } } }\n\
         namespace legacy { int g() { return 2; } }\n\
         int u() { return acme::a() + acme::old::h() + legacy::g(); }\n",
        "namespace acme { int a() { return 0; } }\n\
         namespace other { int g() { return 2; } }\n\
         namespace moved { int h() { return 3; } }\n\
         int u() { return acme::a() + moved::h() + other::g(); }\n",
        "relocate legacy => :: other\nrelocate acme::old => :: moved\n",
        "existing acme",
    );

    // SA4: target moves INTO `acme::newlib` -> refused in both line orders.
    let pre_sa4 = "namespace acme { namespace newlib { int x() { return 1; } } }\n\
                   namespace legacy { int g() { return 2; } }\n\
                   namespace legacy2 { int h() { return 3; } }\n\
                   int u() { return acme::newlib::x() + legacy::g() + legacy2::h(); }\n";
    let post_sa4 = "namespace acme { namespace newlib { int x() { return 1; } namespace sub { int h() { return 3; } } } int g() { return 2; } }\n\
                    int u() { return acme::newlib::x() + acme::g() + acme::newlib::sub::h(); }\n";
    let (pre_recs, pre_facts) = with_files(&[("t.cpp", pre_sa4)], "t.cpp", |i| {
        (
            records(i, &empty, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records"),
            facts(i, slip_digest::ReadOnly::NO_FILE),
        )
    });
    let post_recs = with_files(&[("t.cpp", post_sa4)], "t.cpp", |i| {
        records(i, &empty, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records")
    });
    for (text, line) in [
        (
            "relocate legacy => :: acme\nrelocate legacy2 => acme::newlib :: sub\nexisting acme::newlib\n",
            3,
        ),
        (
            "existing acme::newlib\nrelocate legacy => :: acme\nrelocate legacy2 => acme::newlib :: sub\n",
            1,
        ),
        // SF-B (kills M3e): non-namespace entity `relocate` whose target lies
        // under a listed namespace is refused in both line orders.
        (
            "relocate legacy => :: other\nrelocate legacy::g() => acme::newlib :: g\nexisting acme::newlib\n",
            3,
        ),
        (
            "existing acme::newlib\nrelocate legacy => :: other\nrelocate legacy::g() => acme::newlib :: g\n",
            1,
        ),
        (
            "relocate legacy => :: other\nrelocate legacy::g() => acme::newlib :: g\nexisting acme\n",
            3,
        ),
        (
            "existing acme\nrelocate legacy => :: other\nrelocate legacy::g() => acme::newlib :: g\n",
            1,
        ),
    ] {
        let e = resolve_with(&read(text).unwrap(), &pre_recs, &post_recs, &pre_facts).unwrap_err();
        assert_eq!((e.line, e.kind), (line, ErrorKind::Refused), "SA4: {text}: {e}");
    }
}

// WP-172 item 8: `enumerate`, `members`, `unlisted` text parsing, resolution,
// and every error (`Syntax`, `Duplicate`, `Refused`, `NoUnit`).
#[test]
fn wp172_enumerate_members_unlisted_syntax_and_resolution() {
    let p = pre();

    // Valid forms (in any line order).
    let lines = read("members n\nunlisted n::f(char)\nenumerate\nrelocate n => :: m\n").unwrap();
    assert_eq!(
        lines,
        vec![
            (1, Line::Members(ent(None, "n"))),
            (2, Line::Unlisted(ent(None, "n::f(char)"))),
            (3, Line::Enumerate),
            (4, Line::Relocate { entity: ent(None, "n"), parent: None, name: Some("m".into()) }),
        ]
    );
    let r = resolve(&lines, &p.recs, &[]).unwrap();
    assert!(r.enumerate);
    assert_eq!(r.members, vec![p.n.id()]);
    assert_eq!(r.unlisted, vec![p.f_char.id()]);

    // Syntax errors: `enumerate` with argument, missing entity, without `enumerate`.
    let e = read("enumerate extra").unwrap_err();
    assert_eq!((e.line, e.kind), (1, ErrorKind::Syntax));
    let e = read("enumerate\nmembers").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::Syntax));
    let e = read("enumerate\nunlisted   ").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::Syntax));
    let e = read("members n").unwrap_err();
    assert_eq!((e.line, e.kind), (1, ErrorKind::Syntax));
    assert!(e.detail.contains("members without enumerate"), "{e}");
    let e = read("changed n::C\nunlisted n").unwrap_err();
    assert_eq!((e.line, e.kind), (2, ErrorKind::Syntax));
    assert!(e.detail.contains("unlisted without enumerate"), "{e}");

    // Duplicate `enumerate`, `members`, `unlisted`.
    let e = err("relocate n => :: m\nenumerate\nenumerate", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (3, ErrorKind::Duplicate));
    let e = err("relocate n => :: m\nenumerate\nmembers n\nmembers n", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (4, ErrorKind::Duplicate));
    let e = err("relocate n => :: m\nenumerate\nunlisted n::C\nunlisted n::C", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (4, ErrorKind::Duplicate));

    // Refused: `members` of non-namespace.
    let e = err("relocate n => :: m\nenumerate\nmembers n::C", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (3, ErrorKind::Refused));
    assert!(e.detail.contains("not a namespace"), "{e}");

    // Refused: `enumerate` without a namespace rule (no rules, or only non-namespace rule).
    let e = err("enumerate", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (1, ErrorKind::Refused));
    assert!(e.detail.contains("enumerate without a namespace rule"), "{e}");
    let e = err("relocate n::C => :: D\nenumerate", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (2, ErrorKind::Refused));
    assert!(e.detail.contains("enumerate without a namespace rule"), "{e}");

    // NoUnit for unknown `members` / `unlisted`.
    let e = err("relocate n => :: m\nenumerate\nmembers nosuch", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (3, ErrorKind::NoUnit));
    let e = err("relocate n => :: m\nenumerate\nunlisted nosuch", &p.recs, &[]);
    assert_eq!((e.line, e.kind), (3, ErrorKind::NoUnit));
}

// WP-172 Stage 2 follow-up (review S1): refuse silent `unlisted` and `members`
// amendments — F3 (`unlisted` entity under hand-written whole `existing` ns),
// F4 (`unlisted` ns on or under hand-written whole `existing` ns), direct
// `existing`+`unlisted`, `members` on/under whole `existing`, and F5
// (`unlisted` of class member, nested class member, enumerator, global,
// extern "C", builtin). Valid `unlisted` of a namespace & direct namespace
// member still succeed.
#[allow(clippy::too_many_lines, reason = "tests F3, F4, and F5 refusals across depths 0-2")]
#[test]
fn wp172_followup_silent_amendments_f3_f4_f5() {
    let legacy = key(KeyKind::Namespace, Parent::Root, ident("legacy"), None);
    let acme = key(KeyKind::Namespace, Parent::Root, ident("acme"), None);
    let newlib = key(KeyKind::Namespace, Parent::Unit(acme.id()), ident("newlib"), None);
    let inner = key(KeyKind::Namespace, Parent::Unit(newlib.id()), ident("inner"), None);
    let deep = key(KeyKind::Namespace, Parent::Unit(inner.id()), ident("deep"), None);
    let q = key(KeyKind::Function, Parent::Unit(newlib.id()), ident("q"), Some(Digest([1; 32])));
    let z = key(KeyKind::Function, Parent::Unit(inner.id()), ident("z"), Some(Digest([2; 32])));
    let d = key(KeyKind::Function, Parent::Unit(deep.id()), ident("d"), Some(Digest([7; 32])));
    let cls = key(KeyKind::Class, Parent::Unit(newlib.id()), ident("C"), None);
    let method = key(KeyKind::Function, Parent::Unit(cls.id()), ident("m"), Some(Digest([3; 32])));
    let nested_cls = key(KeyKind::Class, Parent::Unit(cls.id()), ident("Inner"), None);
    let nested_m =
        key(KeyKind::Function, Parent::Unit(nested_cls.id()), ident("n"), Some(Digest([4; 32])));
    let enm = key(KeyKind::Enumeration, Parent::Unit(newlib.id()), ident("E"), None);
    let enumerator = key(KeyKind::Enumerator, Parent::Unit(enm.id()), ident("V"), None);
    let top = key(KeyKind::Function, Parent::Root, ident("top"), Some(Digest([5; 32])));
    let c_fn = key(KeyKind::Function, Parent::CLinkage, ident("c_fn"), Some(Digest([6; 32])));
    let recs = sorted(vec![
        rec(&legacy, "legacy"),
        rec(&acme, "acme"),
        rec(&newlib, "acme::newlib"),
        rec(&inner, "acme::newlib::inner"),
        rec(&deep, "acme::newlib::inner::deep"),
        rec(&q, "acme::newlib::q()"),
        rec(&z, "acme::newlib::inner::z()"),
        rec(&d, "acme::newlib::inner::deep::d()"),
        rec(&cls, "acme::newlib::C"),
        rec(&method, "acme::newlib::C::m()"),
        rec(&nested_cls, "acme::newlib::C::Inner"),
        rec(&nested_m, "acme::newlib::C::Inner::n()"),
        rec(&enm, "acme::newlib::E"),
        rec(&enumerator, "acme::newlib::E::V"),
        rec(&top, "top()"),
        rec(&c_fn, "c_fn()"),
    ]);

    // F3: `unlisted` of direct child or deeper child under hand-written whole `existing`.
    let e = err(
        "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nunlisted acme::newlib::q()",
        &recs,
        &[],
    );
    assert_eq!((e.line, e.kind), (4, ErrorKind::Refused));
    assert!(e.detail.contains("acme::newlib"), "{e}");

    let e = err(
        "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nunlisted acme::newlib::inner::z()",
        &recs,
        &[],
    );
    assert_eq!((e.line, e.kind), (4, ErrorKind::Refused));
    assert!(e.detail.contains("acme::newlib"), "{e}");

    let e = err(
        "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nunlisted acme::newlib::inner::deep::d()",
        &recs,
        &[],
    );
    assert_eq!((e.line, e.kind), (4, ErrorKind::Refused));
    assert!(e.detail.contains("acme::newlib"), "{e}");

    // F4: `unlisted` of nested namespace under hand-written whole `existing` (depths 1, 2, or same ns).
    for ns_name in ["acme::newlib::inner", "acme::newlib::inner::deep"] {
        let e = err(
            &format!(
                "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nunlisted {ns_name}"
            ),
            &recs,
            &[],
        );
        assert_eq!((e.line, e.kind), (4, ErrorKind::Refused));
        assert!(e.detail.contains("acme::newlib"), "{e}");
    }

    let e = err(
        "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nunlisted acme::newlib",
        &recs,
        &[],
    );
    assert_eq!((e.line, e.kind), (4, ErrorKind::Refused));
    assert!(e.detail.contains("both `existing` and `unlisted`"), "{e}");

    let e = err(
        "relocate legacy => :: acme\nenumerate\nexisting acme::newlib::q()\nunlisted acme::newlib::q()",
        &recs,
        &[],
    );
    assert_eq!((e.line, e.kind), (4, ErrorKind::Refused));
    assert!(e.detail.contains("both `existing` and `unlisted`"), "{e}");

    // `members` on or under hand-written whole `existing` is also refused.
    let e = err(
        "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nmembers acme::newlib",
        &recs,
        &[],
    );
    assert_eq!((e.line, e.kind), (4, ErrorKind::Refused));
    assert!(e.detail.contains("members"), "{e}");

    for ns_name in ["acme::newlib::inner", "acme::newlib::inner::deep"] {
        let e = err(
            &format!(
                "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nmembers {ns_name}"
            ),
            &recs,
            &[],
        );
        assert_eq!((e.line, e.kind), (4, ErrorKind::Refused));
        assert!(e.detail.contains("members"), "{e}");
    }

    // F5: class member, nested class member, enum enumerator, global-scope, extern "C".
    for (name, want) in [
        ("acme::newlib::C::m()", "not a direct member of a namespace"),
        ("acme::newlib::C::Inner::n()", "not a direct member of a namespace"),
        ("acme::newlib::E::V", "not a direct member of a namespace"),
        ("top()", "global scope"),
        ("c_fn()", "C language linkage"),
    ] {
        let txt = format!("relocate legacy => :: acme\nenumerate\nunlisted {name}");
        let e = err(&txt, &recs, &[]);
        assert_eq!((e.line, e.kind), (3, ErrorKind::Refused), "{name}: {e}");
        assert!(e.detail.contains(want), "{name}: {e}");
    }

    // Valid `unlisted` of namespace and direct namespace members still succeed!
    let ok = resolve(
        &read("relocate legacy => :: acme\nenumerate\nunlisted acme::newlib::inner\nunlisted acme::newlib::q()\nunlisted acme::newlib::C\n").unwrap(),
        &recs,
        &[],
    )
    .unwrap();
    assert_eq!(ok.unlisted.len(), 3);
}
