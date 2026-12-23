//! Calls whose pattern stays refused although the instantiation decays the
//! literal, and that `spec/verify.md` §4.4 ("Known at this pin") leaves out.
use super::*;
use slip_model::keys::Key;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile, OverlaySpan};
use slip_verify::run::DEFERRED_STRINGS;

pub(super) fn judge_all(name: &str, pre: &str, flags: &[&str]) -> Result<Shard, String> {
    let tree = Tree::new(name, &[("a.cpp", pre)]);
    let observer = tree.observer_of("a.cpp", flags);
    let mapped = tree.map(&observer);
    if mapped.outcome.status != Status::Ok {
        return Err(format!("map: {:?}", mapped.outcome));
    }
    let root =
        Key { parent: Parent::Root, kind: KeyKind::Namespace, name: ident("legacy"), disc: None };
    let member =
        |kind, name| Key { parent: Parent::Unit(root.id()), kind, name: ident(name), disc: None };
    let value = member(KeyKind::Variable, "v");
    let class = member(KeyKind::Class, "S");
    let mut found: Vec<(usize, &str, &str, Option<Digest>)> = Vec::new();
    for (a, b, key) in [
        ("namespace legacy", "namespace acme", None),
        ("legacy::v", "acme::v", Some(value.id())),
        ("legacy::S", "acme::S", Some(class.id())),
        ("BEFORE", "AFTER", None),
    ] {
        found.extend(pre.match_indices(a).map(|(at, _)| (at, a, b, key)));
    }
    found.sort_by_key(|f| f.0);
    let (mut post, mut last) = (String::new(), 0);
    let (mut spans, mut spellings) = (Vec::new(), Vec::new());
    for (at, a, b, key) in found {
        post.push_str(&pre[last..at]);
        let lo = post.len() as u64;
        post.push_str(b);
        let hi = post.len() as u64;
        last = at + a.len();
        spans.push(OverlaySpan {
            pre_lo: at as u64,
            pre_hi: last as u64,
            post_lo: lo,
            post_hi: hi,
        });
        spellings.extend(key.map(|key| Obligation { file: 0, lo, hi, key }));
    }
    post.push_str(&pre[last..]);
    let content = |s: &str| Content {
        size: s.len() as u64,
        content: slip_model::hash::content_digest(s.as_bytes()),
    };
    let overlay = Overlay {
        edits: Digest([1; 32]),
        files: vec![OverlayFile {
            path: bytes(&tree.subject.join("a.cpp")),
            pre: content(pre),
            post: content(&post),
            spans,
        }],
        spellings,
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    overlay.validate().unwrap();
    tree.store.publish_blob(post.as_bytes()).unwrap();
    let id =
        tree.store.publish_object(slip_exec::store::Object::Overlay, &overlay.to_bytes()).unwrap();
    let mut params = tree.params(declared_of(&tree, rename_ns("acme", "legacy"), &[]));
    params.image = Image::overlay(id, overlay.into());
    tree.verify_with(&observer, &params)
}

/// Each form is refused in the pattern only: its one instantiation decays the
/// literal and is accepted. An accepted control has the same shape as a call
/// of a namespace-scope function.
#[test]
fn zz_wp526_lost_moves_that_the_list_does_not_have() {
    let pre = "namespace legacy { int v; }\n";
    let member = "struct M { int rep(const char *, int v) { return v; } };\n";
    let stream = "struct O { O &operator<<(const char *) { return *this; } };\n";
    let free = "int rep(const char *, int v) { return v; }\n";
    let text = "struct V { const char *p; V(const char *s) : p(s) {} };\n\
                int rep(V, int v) { return v; }\n";
    let template = "template<class A> int rep(const char *, A v) { return int(v); }\n";
    let cases = [
        ("function-template", format!("{template}#define ONE(x) rep(#x, x)\ntemplate<class T> int f() {{ return ONE(T(legacy::v)); }}\nint u() {{ return f<int>(); }}\n")),
        ("control", format!("{free}#define ONE(x) rep(#x, x)\ntemplate<class T> int f() {{ return ONE(T(legacy::v)); }}\nint u() {{ return f<int>(); }}\n")),
        ("dependent-object", format!("{member}#define ONE(x) T().rep(#x, x)\ntemplate<class T> int f() {{ return ONE(legacy::v); }}\nint u() {{ return f<M>(); }}\n")),
        ("this-member", "#define ONE(x) this->rep(#x, x)\ntemplate<class T> struct B { int rep(const char *, int v) { return v; } int f() { return ONE(T(legacy::v)); } };\nint u() { return B<int>().f(); }\n".to_owned()),
        ("stream", format!("{stream}#define ONE(x) ((void)(o << #x), x)\ntemplate<class T> int f() {{ T o; return ONE(legacy::v); }}\nint u() {{ return f<O>(); }}\n")),
        ("conditional", format!("{free}#define ONE(x) rep(x ? #x : \"\", x)\ntemplate<class T> int f() {{ return ONE(T(legacy::v)); }}\nint u() {{ return f<int>(); }}\n")),
        ("class-parameter", format!("{text}#define ONE(x) rep(#x, x)\ntemplate<class T> int f() {{ return ONE(T(legacy::v)); }}\nint u() {{ return f<int>(); }}\n")),
    ];
    let mut refused = Vec::new();
    for (name, source) in cases {
        let v = judge_all(&format!("zz-wp526-{name}"), &format!("{pre}{source}"), &[]).unwrap();
        assert_eq!(v.outcome.status, Status::Ok, "{name}: {:?}", v.outcome);
        let notes = v.relaxed.iter().flatten().filter(|n| n.strings > 0).count();
        assert!(notes >= 1, "{name}: the instantiation is accepted");
        if v.verdict.as_ref().unwrap().kind != VerdictKind::Verified {
            assert_eq!(counter(&v, DEFERRED_STRINGS), None);
            refused.push(name);
        }
    }
    let forms = [
        "function-template",
        "dependent-object",
        "this-member",
        "stream",
        "conditional",
        "class-parameter",
    ];
    assert_eq!(refused, forms, "refused in the pattern alone");
}

/// `spec/verify.md` §4.4 says "Uses that Kiln answers `Unknown` stay strict
/// in the pattern and in the instantiation, so the edit is refused". Kiln
/// answers `Unknown` for an argument of a compiler builtin, and this edit is
/// accepted: the literal has a conversion in its own stream, so Kiln is not
/// asked. The program prints the literal's bound, 22 before and 20 after.
#[test]
fn zz_wp526_a_use_that_kiln_answers_unknown_is_accepted() {
    let source = "namespace legacy { int v = 3; }\n\
        template<class T> T pick(int n) { return T(n); }\n\
        #define ONE(x) int(__builtin_object_size(#x, 0) + (x))\n\
        template<class T> int check() { return ONE(pick<T>(legacy::v)); }\n\
        int use() { return check<int>(); }\n";
    let v = judge_all("zz-wp526-builtin", source, &[]).unwrap();
    assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
    assert_eq!(counter(&v, DEFERRED_STRINGS), None);
    assert_eq!(v.relaxed.iter().flatten().filter(|n| n.strings > 0).count(), 2);
}
