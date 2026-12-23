//! Exercise the two parses, the marked ranges and the stored result of a
//! verify job. The claims cover the references to `legacy::v`. Another
//! edit to unclaimed text may change the literal but cannot share that proof.
use super::*;
use slip_model::keys::Key;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile, OverlaySpan};
use slip_verify::run::{DEFERRED_STRINGS, UNWITNESSED_STRINGS};

const REP: &str = "int rep(const char *, int v) { return v; }";
const ONE: &str = "#define ONE(x) rep(#x, x)";
const EXPR: &str = "ONE(pick<T>(legacy::v))";
const INSTANTIATE: &str = "int use() { return check<int>(); }";

/// Every accepted form runs at C++20 and at C++23, and so does a refused form
/// that is new in either or that the two treat differently
/// ([`refused_at_both`]). Every other refused form runs at C++23 alone
/// ([`refused`]). The fixture compiles as C++20, and the last `-std` of a
/// command wins.
const CXX23: &str = "-std=c++23";

// Each `legacy::v` is an edit with a claim. The other entries of `changes` have
// none, and each names one run of the source.
fn verify_case(name: &str, source: &str, flags: &[&str]) -> Shard {
    let shard = judge(name, source, flags);
    assert_eq!(shard.outcome.status, Status::Ok, "{source}\n{:?}", shard.outcome);
    assert_eq!(
        shard.spellings.as_ref().unwrap().held,
        [slip_model::spellings::Span {
            first: 0,
            count: source.matches("legacy::v").count() as u64
        }],
        "{source}"
    );
    shard
}

/// The shard of the edited `source`, read back from its bytes.
fn judge(name: &str, source: &str, flags: &[&str]) -> Shard {
    let pre = format!(
        "namespace legacy {{ int v; }}\ntemplate<class T> T pick(int n) {{ return T(n); }}\n{source}\n"
    );
    let tree = Tree::new(name, &[("a.cpp", &pre)]);
    let observer = tree.observer_of("a.cpp", flags);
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
    let mut changes = vec![("namespace legacy", "namespace acme")];
    if pre.contains("return LEFT(") {
        changes.push(("return LEFT(", "return RIGHT("));
    } else if pre.contains("BEFORE") {
        changes.push(("BEFORE", "AFTER"));
    }
    let mut found: Vec<_> = changes
        .into_iter()
        .map(|(a, b)| {
            assert_eq!(pre.matches(a).count(), 1, "{pre}");
            (pre.find(a).unwrap(), a, b)
        })
        .chain(pre.match_indices("legacy::v").map(|(at, name)| (at, name, "acme::v")))
        .collect();
    found.sort_unstable();
    let (mut post, mut last) = (String::new(), 0);
    let (mut spans, mut claims) = (Vec::new(), Vec::new());
    for (at, a, b) in found {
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
        if a == "legacy::v" {
            claims.push(Obligation { file: 0, lo, hi, key: value.id() });
        }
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
            pre: content(&pre),
            post: content(&post),
            spans,
        }],
        spellings: claims,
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

/// Several forms in one unit, each in the namespace `in_<form>`: one job
/// judges them, and each form is asked for its own findings.
type Forms = [(&'static str, String)];

fn side_by_side(prelude: &str, forms: &Forms) -> String {
    let forms = forms.iter().map(|(form, text)| (space(form), text));
    let forms: Vec<_> =
        forms.map(|(space, text)| format!("namespace {space} {{\n{text}\n}}\n")).collect();
    format!("{prelude}\n{}", forms.concat())
}

fn space(form: &str) -> String {
    format!("in_{}", form.replace('-', "_"))
}

/// `check` with each of `bodies`, where `@` is the call, and `uses`.
fn bodies<const N: usize>(
    bodies: [(&'static str, &str); N],
    uses: &str,
) -> [(&'static str, String); N] {
    bodies.map(|(form, body)| (form, function("", &body.replace('@', EXPR), uses)))
}

/// The recorded witnesses of the changed strings that a pattern defers.
fn deferred_rows(v: &Shard) -> Vec<u64> {
    let sites = v.relaxed.iter().flatten().flat_map(|a| &a.changed);
    sites.filter(|c| c.is_string()).map(|c| c.rows).collect()
}

fn verified(name: &str, source: &str) {
    verified_by(name, source, &["-fclang-compat=19"]);
    verified_by(&format!("{name}-23"), source, &["-fclang-compat=19", CXX23]);
}

fn verified_by(name: &str, source: &str, flags: &[&str]) {
    all_verified(name, source, 1, flags);
}

/// Each of `forms`, side by side, is accepted at both standards.
fn verified_forms(name: &str, prelude: &str, forms: &Forms) {
    let source = side_by_side(prelude, forms);
    all_verified(name, &source, forms.len(), &["-fclang-compat=19"]);
    all_verified(&format!("{name}-23"), &source, forms.len(), &["-fclang-compat=19", CXX23]);
}

/// `count` patterns, each with one instantiation that decays its literal.
fn all_verified(name: &str, source: &str, count: usize, flags: &[&str]) {
    let v = verify_case(name, source, flags);
    assert_eq!(kind(&v), VerdictKind::Verified, "{source}\n{:?}", v.verdict);
    assert_eq!(counter(&v, DEFERRED_STRINGS), Some(count as u64));
    assert_eq!(counter(&v, UNWITNESSED_STRINGS), None);
    assert_eq!(deferred_rows(&v), vec![1; count]);
    let notes: Vec<_> = v.relaxed.iter().flatten().filter(|n| n.strings > 0).collect();
    assert_eq!(notes.len(), 2 * count, "{notes:?}");
    assert!(notes.iter().all(|n| n.strings == 1), "{notes:?}");
}

/// `count` patterns alone: no unit instantiates them, and the report says so.
fn all_unused(name: &str, source: &str, count: usize, flags: &[&str]) {
    let v = verify_case(name, source, flags);
    assert_eq!(kind(&v), VerdictKind::Verified, "{source}\n{:?}", v.verdict);
    assert_eq!(counter(&v, DEFERRED_STRINGS), Some(count as u64));
    assert_eq!(counter(&v, UNWITNESSED_STRINGS), Some(count as u64));
    assert_eq!(deferred_rows(&v), vec![0; count]);
    assert_eq!(v.relaxed.iter().flatten().filter(|n| n.strings > 0).count(), count);
}

/// A form whose refusal does not depend on the standard. Its literal has a
/// second reader, a piece that no claim covers, or a place that is no runtime
/// body, and both standards have the same rule for each of these.
fn refused(name: &str, source: &str) {
    refused_by(name, source, &[CXX23]);
}

/// A form that is new in C++20, or one that C++23 changed: what a lambda and
/// a `constexpr` function may be and hold, and how long the temporaries of a
/// range `for` live.
fn refused_at_both(name: &str, source: &str) {
    refused_by(name, source, &[]);
    refused_by(&format!("{name}-23"), source, &[CXX23]);
}

/// Each of `forms`, side by side, is refused: it has a finding of its own.
fn refused_forms(name: &str, prelude: &str, forms: &Forms, flags: &[&str]) {
    let v = refused_by(name, &side_by_side(prelude, forms), flags);
    let findings = &v.verdict.as_ref().unwrap().findings;
    for (form, text) in forms {
        let own = format!("{}::", space(form));
        assert!(
            findings.iter().any(|f| f.kind == FindingKind::Changed && f.name.contains(&own)),
            "{name}, {form}: {text}\n{findings:?}"
        );
    }
}

fn refused_by(name: &str, source: &str, flags: &[&str]) -> Shard {
    let v = verify_case(name, source, flags);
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
    v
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
    for uses in ["", INSTANTIATE] {
        let forms = [
            ("sizeof", "rep_size(sizeof(#x),x)"),
            ("auto-ref", "([&] { auto &s = #x; return int(sizeof(s)) + (x); }())"),
            ("array", "([&] { char s[] = #x; return int(sizeof(s)) + (x); }())"),
            ("decltype", "rep_size(sizeof(decltype(#x)),x)"),
            ("template", "constant<sizeof(#x)>() + (x)"),
        ]
        .map(|(form, text)| {
            let one = format!("#undef ONE\n#define ONE(x) {text}");
            (form, function(&one, &format!("return {EXPR};"), uses))
        });
        let prelude = "template<unsigned long N> int constant() { return int(N); }
int rep_size(unsigned long n,int x) { return int(n)+x; }";
        refused_forms("wp526-other-uses", prelude, &forms, &[CXX23]);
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
/// expression drops the token, so nothing but the literal shows the edit.
#[test]
fn wp526_unrelated_edit_in_the_same_argument_refuses() {
    let prelude = format!("{REP}\n#define DROP(x)\n{ONE}");
    let call = |token: &str, after: bool| {
        let (arg, drop) = ("pick<T>(legacy::v)", format!("DROP({token})"));
        if after {
            format!("return ONE({arg} {drop});")
        } else {
            format!("return ONE({drop} {arg});")
        }
    };
    for after in [false, true] {
        for uses in ["", INSTANTIATE] {
            refused("wp526-same-argument", &function(&prelude, &call("BEFORE", after), uses));
        }
        let good = function(&prelude, &call("same", after), INSTANTIATE);
        verified("wp526-same-argument-good", &good);
    }
}

/// An argument that is only stringized binds nothing: no reference in the
/// program holds the claim on the edited name, so the literal has no proof.
#[test]
fn wp526_a_name_that_is_only_text_refuses() {
    let prelude = format!("{REP}\n#define TWO(x,y) rep(#x,y)");
    for uses in ["", INSTANTIATE] {
        let source = function(&prelude, "return TWO(legacy::v, pick<T>(1));", uses);
        let v = judge("wp526-only-text", &source, &[CXX23]);
        assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
        assert!(v.spellings.as_ref().unwrap().held.is_empty());
        assert_eq!(kind(&v), VerdictKind::Mismatch, "{source}\n{:?}", v.verdict);
        assert_eq!(counter(&v, DEFERRED_STRINGS), None);
    }
}

/// A constant expression can read the characters, and the function that
/// takes them decays the literal like any other.
#[test]
fn wp526_constant_expressions_refuse() {
    let read = "constexpr int rep(const char *text, int n) { return text[0] + n; }";
    let prelude = format!("template<int N> struct Box {{ enum {{ value = N }}; }};\n{read}\n{ONE}");
    let forms = [
        ("static-assert", "static_assert(@ > 0); return 0;"),
        ("if-constexpr", "if constexpr (@ > 0) return 1; return 0;"),
        ("bound", "char a[@]; return sizeof(a);"),
        ("constexpr-variable", "constexpr int n = @; return n;"),
        ("case", "switch (int(T())) { case @: return 1; } return 0;"),
        ("sizeof", "return sizeof(@);"),
        ("decltype", "decltype(@) n = 0; return n;"),
        ("noexcept", "return noexcept(@);"),
        ("template-argument", "return Box<(@)>::value;"),
        ("alignas", "alignas((@) > 0 ? 8 : 16) int n = 0; return n;"),
        ("enumerator", "enum { E = @ }; return E;"),
        ("static-constexpr", "static constexpr int n = @; return n;"),
        ("constant-braces", "constexpr int n{@}; return n;"),
    ]
    .map(|(form, body)| (form, body.replace('@', "ONE(T(0) + int(sizeof(legacy::v)))")));
    for uses in ["", INSTANTIATE] {
        let forms = forms.clone().map(|(form, body)| (form, function("", &body, uses)));
        refused_forms("wp526-constant", &prelude, &forms, &[CXX23]);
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
    for (name, both, declaration) in [
        ("default", false, "int check(int n = EXPR) { return n; }"),
        ("requires", true, "int check() requires requires { EXPR; } { return 0; }"),
        ("noexcept", false, "int check() noexcept(noexcept(EXPR)) { return 0; }"),
    ] {
        let source = format!(
            "{REP}\n{ONE}\ntemplate<class T> {}\n{INSTANTIATE}",
            declaration.replace("EXPR", EXPR)
        );
        let judged = if both { refused_at_both } else { refused };
        judged(&format!("wp526-{name}"), &source);
    }
}

/// A pattern can be a member of a class template or of a partial
/// specialization, and the call can stand in a condition.
#[test]
fn wp526_other_patterns_and_a_condition() {
    let member = format!("int run() {{ return {EXPR}; }}");
    let class = format!("template<class T> struct P {{ {member} }};");
    let partial =
        format!("template<class T> struct P;\ntemplate<class T> struct P<T*> {{ {member} }};");
    let condition = function("", &format!("if ({EXPR}) return 1; return 0;"), "");
    let alone = [("class", class), ("partial", partial), ("condition", condition)];
    let callers = [
        "int use() { return P<int>().run(); }",
        "int use() { return P<int*>().run(); }",
        INSTANTIATE,
    ];
    let mut called = alone.clone();
    for ((_, text), caller) in called.iter_mut().zip(callers) {
        text.push_str(caller);
    }
    let prelude = format!("{REP}\n{ONE}");
    verified_forms("wp526-patterns", &prelude, &called);
    let alone_source = side_by_side(&prelude, &alone);
    for flags in [&["-fclang-compat=19"][..], &["-fclang-compat=19", CXX23]] {
        all_unused("wp526-patterns-unused", &alone_source, alone.len(), flags);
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
    let v = judge("wp526-pack-written", source, &[CXX23]);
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
    let forms = [
        ("stored", "auto f = [] { return @; }; return f();"),
        ("in-place", "return [] { return @; }();"),
        ("capture", "int k = 1; auto f = [&] { return k + @; }; return f();"),
        ("generic", "auto f = [](auto n) { return ONE(n + legacy::v); }; return f(T{});"),
    ];
    let prelude = format!("{REP}\n{ONE}");
    let alone = side_by_side(&prelude, &bodies(forms, ""));
    let used = bodies(forms, INSTANTIATE);
    for flags in [&["-fclang-compat=19"][..], &["-fclang-compat=19", CXX23]] {
        refused_forms("wp526-lambda", &prelude, &used, &flags[1..]);
        all_unused("wp526-lambda-unused", &alone, forms.len(), flags);
    }
}

/// Lost moves as well: a loop over a range, a `static` variable, a
/// `constexpr` function and a pack whose uses all decay have no proof in the
/// front end's answer.
#[test]
fn wp526_lost_moves_without_a_proof() {
    refused_at_both(
        "wp526-range-for",
        &body("int a[1] = {1}; for (int i : a) return i + @; return 0;", INSTANTIATE),
    );
    refused_at_both("wp526-static-local", &body("static int r = @; return r;", INSTANTIATE));
    refused_at_both(
        "wp526-constexpr",
        &function(&format!("constexpr {REP}\n{ONE}"), &format!("return {EXPR};"), INSTANTIATE),
    );
    refused("wp526-pack-ok", &format!("{PACK}int use() {{ return all<Ok, Ok>(); }}"));
}

/// Lost moves in the pattern alone, at C++23: the instantiation decays the
/// literal and is accepted, but the front end proves no use for the whole
/// literal. No program computes another value after the edit. A plain
/// function in the same place is the control.
#[test]
fn wp526_lost_moves_in_the_pattern_alone() {
    let one = |rep: &str, text: &str| format!("{rep}\n#undef ONE\n#define ONE(x) {text}");
    let call = format!("return {EXPR};");
    let own = "int use() { return check<Own>(); }";
    let this = "template<class T> struct B { int rep(const char *, int v) { return v; }
int f() { return ONE(T(legacy::v)); } };
int use() { return B<int>().f(); }";
    let forms = [
        (
            "function-template",
            function(
                &one(
                    "template<class A> int rep(const char *, A v) { return int(v); }",
                    "rep(#x, x)",
                ),
                &call,
                INSTANTIATE,
            ),
        ),
        (
            "dependent-object",
            function(
                &one(&format!("struct Own {{ {REP} }};"), "T().rep(#x, x)"),
                "return ONE(legacy::v);",
                own,
            ),
        ),
        ("this-member", format!("{}\n{this}", one("", "this->rep(#x, x)"))),
        (
            "stream",
            function(
                &one(
                    "struct Own { Own &operator<<(const char *) { return *this; } };",
                    "((void)(o << #x), x)",
                ),
                "T o; return ONE(legacy::v);",
                own,
            ),
        ),
        ("conditional", function(&one(REP, "rep(x ? #x : \"\", x)"), &call, INSTANTIATE)),
        (
            "class-parameter",
            function(
                &one(
                    "struct V { const char *p; V(const char *s) : p(s) {} };
int rep(V, int v) { return v; }",
                    "rep(#x, x)",
                ),
                &call,
                INSTANTIATE,
            ),
        ),
    ];
    let v = refused_by("wp526-alone", &side_by_side("", &forms), &[CXX23]);
    let findings = &v.verdict.as_ref().unwrap().findings;
    let accepted: Vec<_> = v.relaxed.iter().flatten().filter(|n| n.strings > 0).collect();
    for (form, _) in &forms {
        let own = format!("{}::", space(form));
        let changed = findings.iter().filter(|f| f.name.contains(&own)).count();
        assert_eq!(changed, 1, "{form}: the pattern\n{findings:?}");
        let notes = accepted.iter().filter(|n| n.name.contains(&own)).count();
        assert_eq!(notes, 1, "{form}: the instantiation\n{accepted:?}");
    }
    let control = function(&one(REP, "rep(#x, x)"), &call, INSTANTIATE);
    all_verified("wp526-alone-control", &control, 1, &[CXX23]);
}

/// A known limit, pinned: a literal with an array-to-pointer conversion in
/// its own stream is accepted without asking the front end, also where it
/// would answer `Unknown`. The argument of a compiler builtin has one, and
/// here the value of the program changes: the bound is two shorter.
#[test]
fn wp526_an_argument_of_a_builtin_is_accepted_known_limit() {
    for builtin in ["__builtin_object_size(#x, 0)", "__builtin_strlen(#x)"] {
        let one = format!("#define ONE(x) int({builtin} + (x))");
        let source = function(&one, &format!("return {EXPR};"), INSTANTIATE);
        for flags in [&[][..], &[CXX23]] {
            let v = verify_case("wp526-builtin", &source, flags);
            assert_eq!(kind(&v), VerdictKind::Verified, "{:?}", v.verdict);
            assert_eq!(counter(&v, DEFERRED_STRINGS), None);
            assert_eq!(v.relaxed.iter().flatten().filter(|n| n.strings > 0).count(), 2);
        }
    }
}

const STATIC_MEMBER: &str = "struct Res { int n; Res(int x) : n(x) {} explicit operator bool() const { return n != 0; } };
struct Eq { template<class A> static Res Compare(const char *, const A &a) { return Res(int(a)); } };
#define ONE(x) Eq::Compare(#x, x)";

/// An initializer, a condition variable, a `switch`, and a call of a static
/// member function, which is what the assertions of a test library expand to.
#[test]
fn wp526_initializers_and_static_members() {
    let forms = [
        ("local", "int r = @; return r;"),
        ("if-variable", "if (int r = @) return r; return 0;"),
        ("while-variable", "while (int r = @) return r; return 0;"),
        ("switch", "switch (@) { default: return 0; }"),
    ];
    let prelude = format!("{REP}\n{ONE}");
    verified_forms("wp526-initializers", &prelude, &bodies(forms, INSTANTIATE));
    let forms = [
        ("member", "return @.n;"),
        ("member-variable", "if (const Res r = @) return 1; else return 0;"),
    ];
    verified_forms("wp526-static", STATIC_MEMBER, &bodies(forms, INSTANTIATE));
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
    let forms = [
        ("return", "return @;"),
        ("local", "int r = @; return r;"),
        ("if-variable", "if (int r = @) return r; return 0;"),
        ("switch", "switch (@) { default: return 0; }"),
    ];
    for (name, prelude) in [("free", free), ("member", member)] {
        refused_forms(&format!("wp526-{name}"), &prelude, &bodies(forms, uses), &[CXX23]);
    }
}

/// A call of a function object of a class with one `operator()`, plain or a
/// template, has a proof in every form that a function's call has.
#[test]
fn wp526_function_objects() {
    for (name, operator) in [
        ("plain", "int operator()(const char *, int v) const { return v; }"),
        (
            "template",
            "template<class A> int operator()(const char *, A v) const { return int(v); }",
        ),
    ] {
        let prelude = format!("struct F {{ {operator} }};\n#define ONE(x) F{{}}(#x, x)");
        verified_forms(&format!("wp526-object-{name}"), &prelude, &bodies(CALL_FORMS, INSTANTIATE));
    }
}

const CALL_FORMS: [(&str, &str); 5] = [
    ("return", "return @;"),
    ("local", "int r = @; return r;"),
    ("const-local", "const int r = @; return r;"),
    ("if-variable", "if (int r = @) return r; return 0;"),
    ("for-variable", "for (int r = @; r > 0;) return r; return 0;"),
];

/// The wrong twins, for function objects and for static member functions: an
/// instantiation reads the bound, whether the overload is in the class or
/// comes from a base, or the callee can be evaluated by a compiler. Two more
/// have no proof, though no image of them changes: an explicit specialization
/// and one that a friend declaration names.
#[test]
fn wp526_function_objects_and_static_members_refuse() {
    let object = "#define ONE(x) F{}(#x, x)";
    let member = "#define ONE(x) Q::rep(#x, x)";
    let bound = "(const char (&)[N], long)";
    let uses = "int use() { return check<int>() + check<long>(); }";
    for (name, class, one) in [
        (
            "object-bound",
            "struct F { template<unsigned long N> int operator()(const char (&)[N], int) const { return int(N); } };".to_owned(),
            object,
        ),
        (
            "object-mixed",
            format!("struct F {{ int operator()(const char *, int v) const {{ return v; }} template<unsigned long N> int operator(){bound} const {{ return int(N); }} }};"),
            object,
        ),
        (
            "object-base",
            format!("struct B {{ template<unsigned long N> int operator(){bound} const {{ return int(N); }} }};\nstruct F : B {{ using B::operator(); int operator()(const char *, int v) const {{ return v; }} }};"),
            object,
        ),
        (
            "object-constexpr",
            "struct F { constexpr int operator()(const char *t, int v) const { return t[8] + v; } };".to_owned(),
            object,
        ),
        (
            "object-template-constexpr",
            "struct F { template<class A> constexpr int operator()(const char *t, A v) const { return t[8] + int(v); } };".to_owned(),
            object,
        ),
        (
            "object-friend",
            "struct F { template<class A> int operator()(const char *, A v) const { return int(v); } };\nstruct W { friend int F::operator()<int>(const char *, int) const; };".to_owned(),
            object,
        ),
        (
            "static-base",
            format!("struct B {{ template<unsigned long N> static int rep{bound} {{ return int(N); }} }};\nstruct Q : B {{ using B::rep; static {REP} }};"),
            member,
        ),
        (
            "static-constexpr",
            "struct Q { static constexpr int rep(const char *t, int v) { return t[8] + v; } };".to_owned(),
            member,
        ),
        (
            "static-specialized",
            "struct Q { template<class A> static int rep(const char *, A v) { return int(v); } };\ntemplate<> int Q::rep<long>(const char *t, long) { return int(sizeof(t)); }".to_owned(),
            member,
        ),
    ] {
        let prelude = format!("{class}\n{one}");
        refused_forms(&format!("wp526-{name}"), &prelude, &bodies(CALL_FORMS, uses), &[CXX23]);
    }
}

/// One newer spelling of a pattern: its name, whether it needs C++23, the
/// text around the literal's function, and the uses that instantiate it with
/// `int` alone and with `long` too.
type Newer = (&'static str, bool, &'static str, &'static str, &'static str);

const NEWER: &[Newer] = &[
    (
        "abbreviated",
        false,
        "int check(auto t) { using T = decltype(t); return @; }",
        "int use() { return check(1); }",
        "int use() { return check(1) + check(1L); }",
    ),
    (
        "constrained",
        false,
        "template<class T> concept Small = sizeof(T) <= 8;\ntemplate<Small T> int check() { return @; }",
        "int use() { return check<int>(); }",
        "int use() { return check<int>() + check<long>(); }",
    ),
    (
        "trailing-requires",
        false,
        "template<class T> struct P { int run() requires (sizeof(T) <= 8) { return @; } };",
        "int use() { return P<int>().run(); }",
        "int use() { return P<int>().run() + P<long>().run(); }",
    ),
    (
        "explicit-object",
        true,
        "template<class U> struct P { using V = U; int run(this auto self) { using T = typename decltype(self)::V; return @; } };",
        "int use() { return P<int>().run(); }",
        "int use() { return P<int>().run() + P<long>().run(); }",
    ),
    (
        "static-call",
        true,
        "template<class T> struct P { static int operator()() { return @; } };",
        "int use() { return P<int>()(); }",
        "int use() { return P<int>()() + P<long>()(); }",
    ),
    (
        "subscript",
        true,
        "template<class T> struct P { int operator[](int, int) { return @; } };",
        "int use() { return P<int>()[1, 2]; }",
        "int use() { return P<int>()[1, 2] + P<long>()[1, 2]; }",
    ),
];

/// Every form of C++20 at both standards, those of C++23 at C++23, with the
/// twin whose second instantiation reads the bound.
#[test]
fn wp526_newer_patterns() {
    let mixed = "template<unsigned long N> int rep(const char (&)[N], long) { return int(N); }";
    let good = format!("{REP}\n{ONE}");
    let wrong = format!("{REP}\n{mixed}\n{ONE}");
    for (tag, flags) in [
        ("wp526-newer", &["-fclang-compat=19"][..]),
        ("wp526-newer-23", &["-fclang-compat=19", CXX23]),
    ] {
        let forms = |uses: fn(&Newer) -> &'static str| -> Vec<_> {
            let at = NEWER.iter().filter(|form| !form.1 || flags.contains(&CXX23));
            at.map(|form| (form.0, format!("{}\n{}", form.2.replace('@', EXPR), uses(form))))
                .collect()
        };
        let used = forms(|form| form.3);
        all_verified(tag, &side_by_side(&good, &used), used.len(), flags);
        let alone = forms(|_| "");
        let name = format!("{tag}-unused");
        all_unused(&name, &side_by_side(&good, &alone), alone.len(), flags);
        refused_forms(&format!("{tag}-wrong"), &wrong, &forms(|form| form.4), &flags[1..]);
    }
}

/// A use that a compiler evaluates can read the characters: `consteval`
/// functions (C++20), and either branch of `if consteval` (C++23), which
/// stands in a `constexpr` function.
#[test]
fn wp526_consteval_refuses() {
    let read = "constexpr int rep(const char *text, int n) { return text[0] + n; }";
    let expr = "ONE(T(0) + int(sizeof(legacy::v)))";
    let source = |declaration: &str, uses: &str| {
        format!("{read}\n{ONE}\n{}\n{uses}", declaration.replace('@', expr))
    };
    let known = "static_assert(check<int>() > 0);\nint use() { return check<int>(); }";
    for uses in ["", known] {
        refused_at_both(
            "wp526-consteval",
            &source("template<class T> consteval int check() { return @; }", uses),
        );
        for (name, body) in [
            ("then", "if consteval { return @; } return 1;"),
            ("else", "if consteval { return 1; } else { return @; }"),
            ("not", "if !consteval { return @; } return 1;"),
        ] {
            let text = format!("template<class T> constexpr int check() {{ {body} }}");
            refused(&format!("wp526-if-consteval-{name}"), &source(&text, uses));
        }
    }
}

#[path = "stringized_constants.rs"]
mod stringized_constants;
