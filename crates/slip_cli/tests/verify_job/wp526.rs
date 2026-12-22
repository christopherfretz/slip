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
    let shard = judge(name, source, compat);
    assert_eq!(shard.outcome.status, Status::Ok, "{source}\n{:?}", shard.outcome);
    assert_eq!(
        shard.spellings.as_ref().unwrap().held,
        [slip_model::spellings::Span { first: 0, count: 1 }],
        "{source}"
    );
    shard
}

/// The shard of the edited `source`, read back from its bytes.
fn judge(name: &str, source: &str, compat: &str) -> Shard {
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
    Shard::from_bytes(&shard.to_bytes()).unwrap()
}

fn function(prelude: &str, body: &str, uses: &str) -> String {
    format!("{prelude}\ntemplate<class T> int check() {{ {body} }}\n{uses}")
}

/// The recorded witnesses of the changed strings that a pattern defers.
fn deferred_rows(v: &Shard) -> Vec<u64> {
    let sites = v.relaxed.iter().flatten().flat_map(|a| &a.changed);
    sites.filter(|c| c.is_string()).map(|c| c.rows).collect()
}

fn verified(name: &str, source: &str) {
    let v = verify_case(name, source, "-fclang-compat=19");
    assert_eq!(kind(&v), VerdictKind::Verified, "{source}\n{:?}", v.verdict);
    assert_eq!(counter(&v, DEFERRED_STRINGS), Some(1));
    assert_eq!(counter(&v, UNWITNESSED_STRINGS), None);
    assert_eq!(deferred_rows(&v), [1]);
    let notes: Vec<_> = v.relaxed.iter().flatten().filter(|n| n.strings > 0).collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes.iter().all(|n| n.strings == 1), "{notes:?}");
}

/// The pattern alone: no unit instantiates it, and the report says so.
fn verified_unused(name: &str, source: &str) {
    let v = verify_case(name, source, "-fclang-compat=19");
    assert_eq!(kind(&v), VerdictKind::Verified, "{source}\n{:?}", v.verdict);
    assert_eq!(counter(&v, DEFERRED_STRINGS), Some(1));
    assert_eq!(counter(&v, UNWITNESSED_STRINGS), Some(1));
    assert_eq!(deferred_rows(&v), [0]);
    assert_eq!(v.relaxed.iter().flatten().filter(|n| n.strings > 0).count(), 1);
}

fn refused(name: &str, source: &str) {
    for compat in ["-fclang-compat=19", "-fclang-compat=22"] {
        refused_by(name, source, compat);
    }
}

fn refused_by(name: &str, source: &str, compat: &str) {
    let v = verify_case(name, source, compat);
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
        refused(
            &format!("wp526-{name}-unused"),
            &function(&prelude, &format!("return {EXPR};"), ""),
        );
    }
}

#[test]
fn wp526_foreign_piece_stays_strict_in_pattern_and_instantiation() {
    for (name, rep, spelling) in [
        ("manual", REP, "\"BEFORE\""),
        ("concatenated", REP, "\"BEFORE\" #x"),
        ("concatenated-after", REP, "#x \"BEFORE\""),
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

/// An edit without a claim inside the same argument as the claimed one. The
/// argument is only stringized, so nothing but the literal shows the edit.
#[test]
fn wp526_unrelated_edit_in_the_same_argument_refuses() {
    let prelude = format!("{REP}\n#define TWO(x,y) rep(#x,y)");
    for uses in ["", INSTANTIATE] {
        for argument in ["legacy::v + BEFORE", "BEFORE + legacy::v"] {
            refused(
                "wp526-same-argument",
                &function(&prelude, &format!("return TWO({argument}, pick<T>(1));"), uses),
            );
        }
    }
    let good = function(&prelude, "return TWO(legacy::v + 1, pick<T>(1));", INSTANTIATE);
    verified("wp526-same-argument-good", &good);
}

/// A constant expression can read the characters, and the function that
/// takes them decays the literal like any other.
#[test]
fn wp526_constant_expressions_refuse() {
    let read = "constexpr int rep(const char *text, int n) { return text[0] + n; }";
    let prelude = format!("{read}\n{ONE}");
    for (name, body) in [
        ("static-assert", "static_assert(@ > 0); return 0;"),
        ("if-constexpr", "if constexpr (@ > 0) return 1; return 0;"),
        ("bound", "char a[@]; return sizeof(a);"),
        ("constexpr-variable", "constexpr int n = @; return n;"),
        ("case", "switch (int(T())) { case @: return 1; } return 0;"),
        ("sizeof", "return sizeof(@);"),
    ] {
        let expr = "ONE(T(0) + int(sizeof(legacy::v)))";
        for uses in ["", INSTANTIATE] {
            refused(&format!("wp526-{name}"), &function(&prelude, &body.replace('@', expr), uses));
        }
    }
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

/// A pattern can be a member of a class template or of a partial
/// specialization, and the call can stand in a condition.
#[test]
fn wp526_other_patterns_and_a_condition() {
    let member = format!("int run() {{ return {EXPR}; }}");
    let class = format!("{REP}\n{ONE}\ntemplate<class T> struct P {{ {member} }};\n");
    let partial = format!(
        "{REP}\n{ONE}\ntemplate<class T> struct P;\ntemplate<class T> struct P<T*> {{ {member} }};\n"
    );
    let condition =
        function(&format!("{REP}\n{ONE}"), &format!("if ({EXPR}) return 1; return 0;"), "");
    for (name, source, uses) in [
        ("class", class, "int use() { return P<int>().run(); }"),
        ("partial", partial, "int use() { return P<int*>().run(); }"),
        ("condition", condition, INSTANTIATE),
    ] {
        verified(&format!("wp526-{name}"), &format!("{source}{uses}"));
        verified_unused(&format!("wp526-{name}-unused"), &source);
    }
}

const PACK: &str = "struct Ok { int n; Ok(const char *, int x) : n(x) {} };
struct Bad { int n; template<unsigned long N> Bad(const char (&)[N], int) : n(int(N)) {} };
#define ONE(x) Ts(#x, x).n
template<class... Ts> int all() { return (ONE(legacy::v) + ... + 0); }
";

/// One occurrence in a pack expansion is several uses in one instantiation.
/// The use that decays cannot answer for the one that reads the bound,
/// whichever comes first, and neither can the use of another instantiation.
///
/// The relaxed walk still admits the use that decays: its conversion is in
/// its own stream, and that proof is about this use alone. The use beside it
/// is a literal of the same unit and stays strict, so the unit differs. That
/// is why the refusal is checked on the verdict and not on the number of
/// admitted sites, which is one here.
#[test]
fn wp526_a_pack_with_a_bound_use_refuses() {
    for (name, uses) in [
        ("first", "int use() { return all<Ok, Bad>(); }"),
        ("second", "int use() { return all<Bad, Ok>(); }"),
        ("apart", "int use() { return all<Ok>() + all<Bad>(); }"),
    ] {
        refused(&format!("wp526-pack-{name}"), &format!("{PACK}{uses}"));
    }
}

/// The same with a bound that is written: the image does not compile, so
/// there is nothing to accept.
#[test]
fn wp526_a_pack_with_a_written_bound_refuses() {
    let source = "struct Ok { Ok(const char *); };
struct Bad { const char (&r)[10]; };
#define S(x) #x
template<class... Ts> void all() { ((void)Ts(S(legacy::v)), ...); }
void use() { all<Ok, Bad>(); }
";
    let v = judge("wp526-pack-written", source, "-fclang-compat=19");
    assert_ne!(v.outcome.status, Status::Ok, "{:?}", v.verdict);
    assert!(v.verdict.is_none_or(|v| v.kind != VerdictKind::Verified));
}

fn body(text: &str, uses: &str) -> String {
    function(&format!("{REP}\n{ONE}"), &text.replace('@', EXPR), uses)
}

/// A lost move, not a wrong image: the instantiated call operator decays
/// the literal, but the front end gives no proof for a use inside a lambda.
/// Without an instantiation there is no such use, and the pattern passes.
#[test]
fn wp526_lost_move_lambda_in_an_instantiated_pattern() {
    for (name, text) in [
        ("stored", "auto f = [] { return @; }; return f();"),
        ("in-place", "return [] { return @; }();"),
        ("capture", "int k = 1; auto f = [&] { return k + @; }; return f();"),
        ("generic", "auto f = [](auto n) { return ONE(n + legacy::v); }; return f(T{});"),
    ] {
        refused(&format!("wp526-lambda-{name}"), &body(text, INSTANTIATE));
        verified_unused(&format!("wp526-lambda-{name}-unused"), &body(text, ""));
    }
}

/// Lost moves as well: a loop over a range, a `constexpr` function and a
/// pack whose uses all decay have no proof in the front end's answer.
#[test]
fn wp526_lost_moves_without_a_proof() {
    refused(
        "wp526-range-for",
        &body("int a[1] = {1}; for (int i : a) return i + @; return 0;", INSTANTIATE),
    );
    refused(
        "wp526-constexpr",
        &function(&format!("constexpr {REP}\n{ONE}"), &format!("return {EXPR};"), INSTANTIATE),
    );
    refused("wp526-pack-ok", &format!("{PACK}int use() {{ return all<Ok, Ok>(); }}"));
}

const STATIC_MEMBER: &str = "struct Res { int n; Res(int x) : n(x) {} explicit operator bool() const { return n != 0; } };
struct Eq { template<class A> static Res Compare(const char *, const A &a) { return Res(int(a)); } };
#define ONE(x) Eq::Compare(#x, x)";

/// Uses the front end of this revision does not prove: an initializer, a
/// condition variable, a `switch`, and a call of a static member function,
/// which is what the assertions of a test library expand to.
#[test]
fn wp526_initializers_and_static_members() {
    let judged = refused;
    for (name, text) in [
        ("local", "int r = @; return r;"),
        ("if-variable", "if (int r = @) return r; return 0;"),
        ("while-variable", "while (int r = @) return r; return 0;"),
        ("switch", "switch (@) { default: return 0; }"),
    ] {
        judged(&format!("wp526-{name}"), &body(text, INSTANTIATE));
    }
    for (name, text) in [
        ("member", "return @.n;"),
        ("member-variable", "if (const Res r = @) return 1; else return 0;"),
    ] {
        let source = function(STATIC_MEMBER, &text.replace('@', EXPR), INSTANTIATE);
        judged(&format!("wp526-static-{name}"), &source);
    }
}

/// The wrong twins of the test above, whatever the front end proves: the
/// overload that the second instantiation selects reads the bound.
#[test]
fn wp526_initializers_and_static_members_with_a_bound_refuse() {
    let uses = "int use() { return check<int>() + check<long>(); }";
    let mixed = "template<unsigned long N> int rep(const char (&)[N], long) { return int(N); }";
    let free = format!("{REP}\n{mixed}\n{ONE}");
    let member = format!(
        "struct Eq {{ static {REP}\n{} }};\n#define ONE(x) Eq::rep(#x, x)",
        mixed.replace(" int rep", " static int rep")
    );
    for (name, prelude) in [("free", free), ("member", member)] {
        for (form, text) in [
            ("return", "return @;"),
            ("local", "int r = @; return r;"),
            ("if-variable", "if (int r = @) return r; return 0;"),
            ("switch", "switch (@) { default: return 0; }"),
        ] {
            refused(
                &format!("wp526-{name}-{form}"),
                &function(&prelude, &text.replace('@', EXPR), uses),
            );
        }
    }
}
