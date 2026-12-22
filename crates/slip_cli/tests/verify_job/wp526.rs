//! Exercise the two parses, the marked ranges and the stored result of a
//! verify job. The only claim covers the reference to `legacy::v`. A second
//! edit to unclaimed text may change the literal but cannot share that proof.
use super::*;
use slip_model::keys::Key;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile, OverlaySpan};
use slip_verify::run::{DEFERRED_STRINGS, UNWITNESSED_STRINGS};

const REP: &str = "int rep(const char *, int v) { return v; }";
const ONE: &str = "#define ONE(x) rep(#x, x)";
const EXPR: &str = "ONE(pick<T>(legacy::v))";
const INSTANTIATE: &str = "int use() { return check<int>(); }";

// Each entry in changes identifies exactly one edited run on both sides.
// Optional foreign bytes occur outside the claimed range.
fn verify_case(name: &str, source: &str, compat: &str) -> Shard {
    let pre = format!(
        "namespace legacy {{ int v; }}\ntemplate<class T> T pick(int n) {{ return T(n); }}\n{source}\n"
    );
    let tree = Tree::new(name, &[("a.cpp", &pre)]);
    let observer = tree.observer_of("a.cpp", &[compat]);
    let mapped = tree.map(&observer);
    assert_eq!(mapped.outcome.status, Status::Ok, "{pre}\n{:?}", mapped.outcome);
    let root =
        Key { parent: Parent::Root, kind: KeyKind::Namespace, name: ident("legacy"), disc: None };
    let value = Key {
        parent: Parent::Unit(root.id()),
        kind: KeyKind::Variable,
        name: ident("v"),
        disc: None,
    };
    let mut changes = vec![("namespace legacy", "namespace acme"), ("legacy::v", "acme::v")];
    if pre.contains("return LEFT(") {
        changes.push(("return LEFT(", "return RIGHT("));
    } else if pre.contains("BEFORE") {
        changes.push(("BEFORE", "AFTER"));
    }
    let post = changes.iter().fold(pre.clone(), |text, &(a, b)| text.replace(a, b));
    let mut spans = Vec::new();
    for (a, b) in changes {
        assert_eq!(pre.matches(a).count(), 1, "{pre}");
        assert_eq!(post.matches(b).count(), 1, "{post}");
        let pre_lo = pre.find(a).unwrap() as u64;
        let post_lo = post.find(b).unwrap() as u64;
        spans.push(OverlaySpan {
            pre_lo,
            pre_hi: pre_lo + a.len() as u64,
            post_lo,
            post_hi: post_lo + b.len() as u64,
        });
    }
    let claim = Obligation { file: 0, lo: spans[1].post_lo, hi: spans[1].post_hi, key: value.id() };
    spans.sort_by_key(|s| s.pre_lo);
    let content = |s: &str| Content {
        size: s.len() as u64,
        content: slip_model::hash::content_digest(s.as_bytes()),
    };
    let overlay = Overlay {
        edits: Digest([1; 32]),
        files: vec![OverlayFile {
            path: bytes(&tree.subject.join("a.cpp")),
            pre: content(&pre),
            post: content(&post),
            spans,
        }],
        spellings: vec![claim],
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
    let shard = tree.verify_with(&observer, &params).unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{post}\n{:?}", shard.outcome);
    let v = Shard::from_bytes(&shard.to_bytes()).unwrap();
    assert_eq!(
        v.spellings.as_ref().unwrap().held,
        [slip_model::spellings::Span { first: 0, count: 1 }],
        "{pre}"
    );
    v
}

fn function(prelude: &str, body: &str, uses: &str) -> String {
    format!("{prelude}\ntemplate<class T> int check() {{ {body} }}\n{uses}")
}

fn verified(name: &str, source: &str) {
    let v = verify_case(name, source, "-fclang-compat=19");
    assert_eq!(kind(&v), VerdictKind::Verified, "{source}\n{:?}", v.verdict);
    assert_eq!(counter(&v, DEFERRED_STRINGS), Some(1));
    assert_eq!(counter(&v, UNWITNESSED_STRINGS), None);
    let notes: Vec<_> = v.relaxed.iter().flatten().filter(|n| n.strings > 0).collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes.iter().all(|n| n.strings == 1), "{notes:?}");
}

fn refused(name: &str, source: &str) {
    let v = verify_case(name, source, "-fclang-compat=22");
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{name}\n{source}\n{:?}", v.verdict);
    let findings = &v.verdict.as_ref().unwrap().findings;
    assert!(
        findings
            .iter()
            .any(|f| matches!(f.kind, FindingKind::Changed | FindingKind::DerivedChanged)),
        "{name}\n{findings:?}"
    );
    assert_eq!(counter(&v, DEFERRED_STRINGS), None, "{name}");
    assert_eq!(counter(&v, UNWITNESSED_STRINGS), None, "{name}");
}

#[test]
fn wp526_member_template_and_forwarded_call() {
    verified(
        "wp526-member",
        &format!(
            "{REP}\n{ONE}\nstruct P {{ template<class T> int run() {{ return {EXPR}; }} }};\nint use() {{ return P().run<int>(); }}"
        ),
    );
    verified(
        "wp526-forward",
        &function(
            &format!("{REP}\n{ONE}\n#define TWO(x) ONE(x)"),
            "return TWO(pick<T>(legacy::v));",
            INSTANTIATE,
        ),
    );
}

#[test]
fn wp526_two_arguments_only_the_marked_one_changes() {
    verified(
        "wp526-two",
        &function(
            "int rep(const char *, const char *, int v) { return v; }\n#define TWO(x,y) rep(#x,#y,x)",
            "return TWO(pick<T>(legacy::v), untouched);",
            INSTANTIATE,
        ),
    );
}

#[test]
fn wp526_deduced_bound_and_mixed_specializations_refuse() {
    let by_bound = "template<unsigned long N> int rep(const char (&)[N], int) { return int(N); }";
    let mixed = "int rep(const char*, int v) { return v; }\ntemplate<unsigned long N> int rep(const char (&)[N], long) { return int(N); }";
    let unknown = "int rep(const char*, int v) { return v; }\ntemplate<class U> int rep(const char*, U v) { return int(v); }";
    for (tag, rep, uses) in [
        ("wp526-bound", by_bound, INSTANTIATE),
        ("wp526-mixed", mixed, "int use() { return check<int>() + check<long>(); }"),
        ("wp526-mixed-reverse", mixed, "int use() { return check<long>() + check<int>(); }"),
        ("wp526-unknown", unknown, "int use() { return check<int>() + check<double>(); }"),
    ] {
        refused(tag, &function(&format!("{rep}\n{ONE}"), &format!("return {EXPR};"), uses));
    }
}

#[test]
fn wp526_other_uses_are_not_deferred_arguments() {
    for (name, definition) in [
        ("sizeof", "rep_size(sizeof(#x),x)"),
        ("auto-ref", "([&] { auto &s = #x; return int(sizeof(s)) + (x); }())"),
        ("array", "([&] { char s[] = #x; return int(sizeof(s)) + (x); }())"),
        ("decltype", "rep_size(sizeof(decltype(#x)),x)"),
        ("template", "constant<sizeof(#x)>() + (x)"),
    ] {
        let prelude = format!(
            "template<unsigned long N> int constant() {{ return int(N); }}\nint rep_size(unsigned long n,int x) {{ return int(n)+x; }}\n#define ONE(x) {definition}"
        );
        refused(
            &format!("wp526-{name}"),
            &function(&prelude, &format!("return {EXPR};"), INSTANTIATE),
        );
    }
}

#[test]
fn wp526_foreign_piece_stays_strict_in_pattern_and_instantiation() {
    for (name, rep, spelling) in [
        ("manual", REP, "\"BEFORE\""),
        ("concatenated", REP, "\"BEFORE\" #x"),
        ("pasted", "int rep(const char8_t *,int x){return x;}", "PASTE(u8, \"BEFORE\")"),
    ] {
        let prelude = format!("{rep}\n#define PASTE(a,b) a##b\n#define ONE(x) rep({spelling}, x)");
        for uses in ["", INSTANTIATE] {
            refused(
                &format!("wp526-{name}"),
                &function(&prelude, &format!("return {EXPR};"), uses),
            );
        }
    }
}

#[test]
fn wp526_unrelated_edit_cannot_pay_for_the_other_argument() {
    let prelude = format!("{REP}\n#define TWO(x,y) rep(#y,x)");
    for uses in ["", INSTANTIATE] {
        refused(
            "wp526-outside",
            &function(&prelude, "return TWO(pick<T>(legacy::v), BEFORE);", uses),
        );
    }
}

#[test]
fn wp526_lambda_has_its_own_holders() {
    let source = function(
        &format!("{REP}\n{ONE}"),
        "auto f = [](auto n) { return ONE(n + legacy::v); }; return f(T{});",
        INSTANTIATE,
    );
    refused("wp526-lambda", &source);
}

#[test]
fn wp526_unchanged_argument_and_a_hand_edit_beside_the_macro() {
    let switch = format!("{REP}\n#define LEFT(x,y,z) rep(#y,x)\n#define RIGHT(x,y,z) rep(#z,x)");
    let literal = format!("{REP}\n{ONE}");
    for uses in ["", INSTANTIATE] {
        refused(
            "wp526-other-token",
            &function(&switch, "return LEFT(pick<T>(legacy::v), first, second);", uses),
        );
        refused(
            "wp526-beside",
            &function(&literal, &format!("return rep(\"BEFORE\", {EXPR});"), uses),
        );
    }
}

#[test]
fn wp526_default_argument_requires_and_noexcept_are_not_function_bodies() {
    for (name, declaration) in [
        ("default", "int check(int n = EXPR) { return n; }"),
        ("requires", "int check() requires requires { EXPR; } { return 0; }"),
        ("noexcept", "int check() noexcept(noexcept(EXPR)) { return 0; }"),
    ] {
        let source = format!(
            "{REP}\n{ONE}\ntemplate<class T> {}\n{INSTANTIATE}",
            declaration.replace("EXPR", EXPR)
        );
        refused(&format!("wp526-{name}"), &source);
    }
}
