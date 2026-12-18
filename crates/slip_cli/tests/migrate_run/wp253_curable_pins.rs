//! Curable refusals pin only their cure (`spec/migrate.md` §11.4, A-applied
//! and the judge pass): a using-declarator refused for editability pins its
//! own target and the names that trusted its shadow are retried; a judge site
//! waits for the judge on its basis, and pins when the judge refuses it or no
//! other pin re-folds that basis.

use super::wp438_judge::run_with_options;
use super::*;

/// The rounds of `summary`.
fn rounds(summary: &Value) -> &[Value] {
    get_field(summary, "rounds").and_then(Value::as_array).unwrap()
}

/// The refusal classes of each pin line in round `round`'s pin explanation.
fn pin_classes(root: &Path, round: usize) -> Vec<String> {
    fs::read_to_string(root.join(format!("store/pins-explain.{round}")))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.strip_prefix("pin\t"))
        .filter_map(|line| line.split('\t').find_map(|f| f.strip_prefix("classes=")))
        .map(str::to_owned)
        .collect()
}

/// The refusal reasons of each site line in round `round`'s pin explanation.
fn site_reasons(root: &Path, round: usize) -> Vec<String> {
    fs::read_to_string(root.join(format!("store/pins-explain.{round}")))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.strip_prefix("site\t"))
        .filter_map(|line| line.split('\t').nth(1))
        .map(str::to_owned)
        .collect()
}

/// The `sites_by_class` of every judge pass of `round`.
fn pass_classes(round: &Value) -> Vec<Value> {
    get_field(round, "judge_passes")
        .and_then(Value::as_array)
        .map(|passes| {
            passes.iter().filter_map(|p| get_field(p, "sites_by_class")).cloned().collect()
        })
        .unwrap_or_default()
}

fn assert_complete(summary: &Value) {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(summary, "plan_state"), Some("complete"), "{summary:?}");
}

/// The `BitmaskEnum` shape: the operator templates' using-declarations are
/// written in a macro whose parameter is named like the target root, so no
/// rooted spelling may be written there (`macro_body`, captured). The
/// declarators pin their targets only; `a & b` in the moving template trusts
/// their shadow and is retried, not pinned. Next round the targets stay, the
/// declarators are kept as written, and the template, the enum and the
/// invocation move. Before, `a & b` pinned the template (`shadow_declined`)
/// and each declarator its own using-declaration, so nothing moved.
const BITMASK: &str = "#define ENABLE(acme) \\\n  using ::legacy::detail::operator~; \\\n  \
                       using ::legacy::detail::operator&;\n\
                       namespace legacy {\nnamespace detail {\n\
                       template<class E> E operator&(E a, E b) { return E(int(a) & int(b)); }\n\
                       template<class E> E operator~(E a) { return E(~int(a)); }\n}\n\
                       ENABLE(x)\nenum class Flags { A = 1, B = 2 };\n\
                       template<class T> struct Map {\n  T v;\n  \
                       bool has(Flags a, Flags b) const { return int(a & b) != 0; }\n};\n}\n\
                       int main() { legacy::Map<int> m{1}; \
                       return m.has(legacy::Flags::A, legacy::Flags::B); }\n";

#[test]
fn wp253_bitmask_declarator_refused_for_editability_pins_only_its_target() {
    let root = test_root("wp253-bitmask");
    let summary = run_with_options(&root, "4", BITMASK, "", &[], &[]);
    assert_complete(&summary);
    let rounds = rounds(&summary);
    assert_eq!(rounds.len(), 2, "{summary:?}");
    // Round 1: two declarators refuse `macro_body`; `a & b` refuses
    // `shadow_declined` and is retried, taking no pin.
    let reasons = site_reasons(&root, 1);
    assert_eq!(reasons.iter().filter(|r| *r == "macro_body").count(), 2, "{reasons:?}");
    assert_eq!(reasons.iter().filter(|r| *r == "shadow_declined").count(), 1, "{reasons:?}");
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(2), "{summary:?}");
    assert_eq!(pin_classes(&root, 1), ["macro_body", "macro_body"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    // The operator templates stay; their declarators are kept as written.
    assert!(patch.contains("namespace legacy { namespace detail { template<class E> E operator&"));
    assert!(!patch.contains("-  using ::legacy::detail::operator&;"), "{patch}");
    // The template, the enum and the invocation move.
    assert!(patch.contains("+namespace acme {\n namespace detail {"), "{patch}");
    assert!(patch.contains("+int main() { acme::Map<int> m{1}; return m.has(acme::Flags::A"));
    wp343_compile_image(
        "wp253-bitmask",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// The site lines of round `round`'s pin explanation whose reason is `reason`.
fn sites_of(root: &Path, round: usize, reason: &str) -> Vec<String> {
    fs::read_to_string(root.join(format!("store/pins-explain.{round}")))
        .unwrap_or_default()
        .lines()
        .filter(|line| {
            line.strip_prefix("site\t").and_then(|l| l.split('\t').nth(1)) == Some(reason)
        })
        .map(str::to_owned)
        .collect()
}

/// The `BitmaskEnum` shape with `a & b` written through a macro (`AND(a, b)`):
/// the name is refused `shadow_declined` at a macro site, and it is retried
/// there as it is outside a macro (`spec/migrate.md` §11.4 A-applied). Before,
/// a name a macro writes was never retried, so it pinned its holder in round
/// 1 and nothing moved.
#[test]
fn wp253_shadow_name_written_by_a_macro_is_retried() {
    let root = test_root("wp253-macro-name");
    let src = format!(
        "#define AND(x, y) ((x) & (y))\n{}",
        BITMASK.replace("return int(a & b) != 0;", "Flags r = AND(a, b); return int(r) != 0;")
    );
    let summary = run_with_options(&root, "4", &src, "", &[], &[]);
    assert_complete(&summary);
    let rounds = rounds(&summary);
    assert_eq!(rounds.len(), 2, "{summary:?}");
    let shadow = sites_of(&root, 1, "shadow_declined");
    let [site] = shadow.as_slice() else { panic!("one shadow_declined site: {shadow:?}") };
    assert!(site.contains("\tmacro=true\t"), "{site}");
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(2), "{summary:?}");
    assert_eq!(pin_classes(&root, 1), ["macro_body", "macro_body"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("namespace legacy { namespace detail { template<class E> E operator&"));
    assert!(patch.contains("+int main() { acme::Map<int> m{1}; return m.has(acme::Flags::A"));
    wp343_compile_image(
        "wp253-macro-name",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// A using-declarator written as a whole macro argument
/// (`USING(legacy::detail::combine)`) is read at tier 1 and refused
/// `crossing`, with no `macro_body` refusal anywhere. `combine(a, b)` in the
/// moving template trusts its shadow, is refused `shadow_declined` and is
/// retried, not pinned (`spec/migrate.md` §11.4 A-applied: `crossing` is an
/// editability refusal). Round 1 pins only the target; round 2 keeps the
/// argument as written and moves the rest.
#[test]
fn wp253_shadow_name_trusting_a_crossing_declarator_is_retried() {
    let root = test_root("wp253-crossing");
    let src = "#define USING(n) using n;\n\
               namespace legacy {\nnamespace detail {\n\
               template<class E> E combine(E a, E b) { return E(int(a) & int(b)); }\n}\n\
               USING(legacy::detail::combine)\n\
               enum class Flags { A = 1, B = 2 };\n\
               template<class T> struct Map {\n  T v;\n  \
               bool has(Flags a, Flags b) const { return int(combine(a, b)) != 0; }\n};\n}\n\
               int main() { legacy::Map<int> m{1}; \
               return m.has(legacy::Flags::A, legacy::Flags::B); }\n";
    let summary = run_with_options(&root, "4", src, "", &[], &[]);
    assert_complete(&summary);
    let rounds = rounds(&summary);
    assert_eq!(rounds.len(), 2, "{summary:?}");
    let reasons = site_reasons(&root, 1);
    assert_eq!(reasons, ["crossing", "shadow_declined"], "{reasons:?}");
    let crossing = sites_of(&root, 1, "crossing");
    let [declarator] = crossing.as_slice() else { panic!("one crossing site: {crossing:?}") };
    assert!(declarator.contains("\tlegacy::detail::combine\t"), "{declarator}");
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(1), "{summary:?}");
    assert_eq!(pin_classes(&root, 1), ["crossing"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("namespace legacy { namespace detail { template<class E> E combine"));
    assert!(!patch.contains("-USING(legacy::detail::combine)"), "{patch}");
    assert!(patch.contains("+int main() { acme::Map<int> m{1}; return m.has(acme::Flags::A"));
    wp343_compile_image(
        "wp253-crossing",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// A dependent `a & b` whose candidates come through two using-declarations:
/// one refused `macro_body` (captured), the other refused
/// `declarator_placement_unknown` (its target is itself introduced by a
/// captured using-declaration). The second is no editability refusal, so the
/// name is not retried: it pins in round 1 (`spec/migrate.md` §11.4 A-applied).
#[test]
fn wp253_shadow_name_pins_when_a_trusted_declarator_refuses_otherwise() {
    let root = test_root("wp253-two-shadows");
    let src = "#define ENABLE(acme) using ::legacy::detail::operator&;\n\
               #define ENABLE2(acme) using ::legacy::other::operator&;\n\
               namespace legacy {\nnamespace detail {\n\
               template<class E> E operator&(E a, E b) { return E(int(a) & int(b)); }\n}\n\
               namespace other {\nstruct Tag { int v; };\n\
               inline Tag operator&(Tag a, Tag) { return a; }\n}\n\
               namespace mid {\nENABLE2(x)\n}\n\
               ENABLE(x)\nusing ::legacy::mid::operator&;\n\
               enum class Flags { A = 1, B = 2 };\n\
               template<class T> struct Map {\n  \
               bool has(T a, T b) const { return int(a & b) != 0; }\n};\n}\n\
               int main() { legacy::Map<legacy::Flags> m; \
               return m.has(legacy::Flags::A, legacy::Flags::B); }\n";
    let summary = run_with_options(&root, "4", src, "", &[], &[]);
    let stop = get_str(&summary, "stop_reason");
    assert_eq!(stop, Some("refusal_free"), "{summary:?}");
    let first = &rounds(&summary)[0];
    let reasons = site_reasons(&root, 1);
    assert_eq!(reasons.iter().filter(|r| *r == "macro_body").count(), 2, "{reasons:?}");
    assert_eq!(
        reasons.iter().filter(|r| *r == "declarator_placement_unknown").count(),
        1,
        "{reasons:?}"
    );
    assert_eq!(sites_of(&root, 1, "shadow_declined").len(), 1, "{reasons:?}");
    assert_eq!(get_u64(first, "lookup_retries"), Some(0), "{summary:?}");
    let classes = pin_classes(&root, 1);
    assert!(classes.iter().any(|c| c == "shadow_declined"), "{classes:?}");
}

/// The same `a & b`, its second candidate brought by `using mid::operator&;`,
/// which trusts the shadow of the captured `ENABLE2` declarator in `mid`. That
/// declarator refuses `macro_body`, so `using mid::operator&;` is declined in
/// turn (`shadow_declined`): it is retried itself, its only declarator being
/// curable, but `a & b`, which trusted it, is not, and pins in round 1
/// (`spec/migrate.md` §11.4 A-applied).
#[test]
fn wp253_shadow_name_pins_when_a_trusted_declarator_is_declined_in_turn() {
    let root = test_root("wp253-declined-in-turn");
    let src = "#define ENABLE(acme) using ::legacy::detail::operator&;\n\
               #define ENABLE2(acme) using ::legacy::other::operator&;\n\
               namespace legacy {\nnamespace detail {\n\
               template<class E> E operator&(E a, E b) { return E(int(a) & int(b)); }\n}\n\
               namespace other {\nstruct Tag { int v; };\n\
               inline Tag operator&(Tag a, Tag) { return a; }\n}\n\
               namespace mid {\nENABLE2(x)\n}\n\
               ENABLE(x)\nusing mid::operator&;\n\
               enum class Flags { A = 1, B = 2 };\n\
               template<class T> struct Map {\n  \
               bool has(T a, T b) const { return int(a & b) != 0; }\n};\n}\n\
               int main() { legacy::Map<legacy::Flags> m; \
               return m.has(legacy::Flags::A, legacy::Flags::B); }\n";
    let summary = run_with_options(&root, "4", src, "", &[], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let first = &rounds(&summary)[0];
    let reasons = site_reasons(&root, 1);
    assert_eq!(
        reasons,
        ["macro_body", "macro_body", "shadow_declined", "shadow_declined"],
        "{reasons:?}"
    );
    let declined = sites_of(&root, 1, "shadow_declined");
    let [declarator, name] = declined.as_slice() else { panic!("{declined:?}") };
    assert!(declarator.contains("\tlegacy::other::operator&("), "{declarator}");
    assert!(name.contains("\tlegacy::Map\t"), "{name}");
    // Only the declarator is retried; the name pins its holder.
    assert_eq!(get_u64(first, "lookup_retries"), Some(1), "{summary:?}");
    assert!(get_u64(first, "pins_added").unwrap() > 2, "{summary:?}");
    let classes = pin_classes(&root, 1);
    assert!(classes.iter().any(|c| c == "shadow_declined"), "{classes:?}");
}

/// `legacy::sort(r, lambda)` among four overload templates, in a header two
/// units read: the planner refuses it `anchor_unnamed`, the hand-off to the
/// judge's post check.
const SORT_H: &str = "#pragma once\nnamespace legacy {\n\
                      template<class R, class C> void sort(R &r, C c) { c(r, r); }\n\
                      template<class I, class C> void sort(I a, I b, C c) { c(a, b); }\n\
                      template<class R> void sort(R &r) { (void)r; }\n\
                      template<class I> void sort(I a, I b) { (void)a; (void)b; }\n}\n\
                      template<class N> void legalize(N &result) {\n  \
                      legacy::sort(result, [&](N &a, N &b) { return &a < &b; });\n}\n";

/// A macro invocation refused `macro_body`, so round 1 pins before judging.
const REGISTRY_USER: &str = "#include \"own.h\"\nINSTREG(legacy::GCRegistry)\n\
                             inline int user() { return legacy::Registry<legacy::GCS>::Head ? 1 : 0; }\n";

/// Round 1 is refused for another reason (`macro_body`): the joined
/// `anchor_unnamed` site in the shared header defers its pins. Round 2 judges
/// it on the post-pin basis, certifies it and moves it.
#[test]
fn wp253_deferred_anchor_unnamed_site_is_certified_after_a_refused_round() {
    let root = test_root("wp253-deferred-sort");
    let a = "#include \"sort.h\"\n#include \"registry-user.h\"\n\
             int a() { int x = 0; legalize(x); return x + user(); }\n";
    let b = "#include \"sort.h\"\nint b() { long y = 0; legalize(y); return int(y); }\n";
    let summary = run_with_options(
        &root,
        "4",
        "int main() { return 0; }\n",
        "",
        &[
            ("own.h", wp378_namespace_pin::WP378_REGISTRY),
            ("registry-user.h", REGISTRY_USER),
            ("sort.h", SORT_H),
            ("a.cpp", a),
            ("b.cpp", b),
        ],
        &[],
    );
    assert_complete(&summary);
    let rounds = rounds(&summary);
    assert_eq!(rounds.len(), 2, "{summary:?}");
    let first = &rounds[0];
    assert_eq!(get_u64(first, "m4.rq.judge.joined"), Some(1), "{summary:?}");
    assert_eq!(get_u64(first, "m4.rq.judge.passes"), Some(0), "{summary:?}");
    let pre_pin = get_field(first, "m4.rq.judge.pre_pin").unwrap();
    assert_eq!(get_u64(pre_pin, "macro_body"), Some(5), "{summary:?}");
    assert!(site_reasons(&root, 1).iter().any(|r| r == "spell_rejected"));
    assert_eq!(pin_classes(&root, 1), ["macro_body"]);
    let second = &rounds[1];
    assert_eq!(get_u64(second, "m4.rq.judge.passes"), Some(1), "{summary:?}");
    assert_eq!(get_u64(second, "m4.rq.cert.post"), Some(1), "{summary:?}");
    let classes = pass_classes(second);
    assert_eq!(get_u64(&classes[0], "spell_rejected:anchor_unnamed"), Some(1), "{classes:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+  acme::sort(result, [&](N &a, N &b)"), "{patch}");
    wp343_compile_image(
        "wp253-deferred-sort",
        &root.join("src"),
        &root.join("vfs.json"),
        &["a.cpp", "b.cpp"],
        &patch,
    );
}

/// The deferred site's judgement is refused (its move collides with an
/// existing `acme::pick(long)`): it pins in that round and stays.
#[test]
fn wp253_deferred_site_pins_when_the_judge_refuses_it() {
    let root = test_root("wp253-deferred-refuted");
    let source = "#include \"registry-user.h\"\n\
                  namespace acme { int pick(long) { return 99; } }\n\
                  namespace legacy {\n\
                  template <class T> int pick(T t) { return int(t); }\n\
                  int pick(int t) { return t; }\n\
                  }\n\
                  template <class T> int call(T t) { return legacy::pick(t); }\n\
                  int main() { return call(42L) - 42 + user(); }\n";
    let summary = run_with_options(
        &root,
        "4",
        source,
        "",
        &[("own.h", wp378_namespace_pin::WP378_REGISTRY), ("registry-user.h", REGISTRY_USER)],
        &[],
    );
    assert_complete(&summary);
    let rounds = rounds(&summary);
    assert_eq!(rounds.len(), 3, "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "m4.rq.judge.joined"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "m4.rq.judge.passes"), Some(0), "{summary:?}");
    assert_eq!(pin_classes(&root, 1), ["macro_body"]);
    let second = &rounds[1];
    assert!(get_u64(second, "m4.rq.judge.passes").unwrap() >= 1, "{summary:?}");
    assert_eq!(get_u64(second, "m4.rq.cert.post"), Some(0), "{summary:?}");
    assert!(get_u64(second, "m4.rq.judge.refuted").unwrap() >= 1, "{summary:?}");
    assert_eq!(pin_classes(&root, 2), ["spell_rejected", "spell_rejected"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("acme::pick(t)"), "{patch}");
    assert!(!patch.contains("-template <class T> int call(T t)"), "{patch}");
}

/// A round whose other refusals take no new pin (`inline_view`, `pin none`)
/// would stop with the joined `anchor_unnamed` site neither judged nor pinned.
/// The site pins instead, and the next round reaches the residue budget.
#[test]
fn wp253_deferred_site_pins_when_no_other_pin_refolds_its_basis() {
    let root = test_root("wp253-deferred-stuck");
    let h = "#pragma once\ninline namespace legacy { inline int s() { return 0; } }\n";
    let bad = "#include \"h.h\"\n#define CALL_S s()\n\
               namespace legacy { inline int m() { return 1; } }\n\
               inline int u() { return CALL_S; }\n";
    let b = "#include \"sort.h\"\nvoid b() { int x = 0; legalize(x); }\n";
    let summary = run_with_options(
        &root,
        "4",
        "#include \"sort.h\"\nint main() { int x = 0; legalize(x); return x; }\n",
        "stay legacy::s()\n",
        &[("h.h", h), ("sort.h", SORT_H), ("bad.cpp", bad), ("b.cpp", b)],
        &["--residue-budget", "1"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("residue"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("residue"), "{summary:?}");
    let rounds = rounds(&summary);
    assert_eq!(rounds.len(), 3, "{summary:?}");
    let second = &rounds[1];
    assert_eq!(get_u64(second, "m4.rq.judge.joined"), Some(1), "{summary:?}");
    assert_eq!(get_u64(second, "m4.rq.judge.passes"), Some(0), "{summary:?}");
    assert_eq!(get_u64(second, "pins_added"), Some(4), "{summary:?}");
    assert_eq!(pin_classes(&root, 2), ["spell_rejected"; 4]);
    let residue = get_field(&summary, "residue").and_then(Value::as_array).unwrap();
    let [site] = residue else { panic!("one residue site: {residue:?}") };
    assert!(get_str(site, "path").unwrap().ends_with("/bad.cpp"), "{site:?}");
}

/// The three `anchor_unnamed` shapes of the qualified dependent calls, in a
/// header two units read.
const K3_H: &str = "#pragma once\nnamespace legacy {\nstruct Keep { int v; };\n\
                    template<class R, class C> void sort(R &r, C c) { c(r, r); }\n\
                    template<class I, class C> void sort(I a, I b, C c) { c(a, b); }\n\
                    template<class T> int bit_width(T v) { return v ? 1 + bit_width<T>(v >> 1) : 0; }\n\
                    template<class T> T bit_ceil(T v) { \
                    return v <= 1 ? 1 : T(1) << legacy::bit_width<T>(v - 1u); }\n\
                    template<class I> struct range { I b, e; };\n\
                    template<class I> range<I> make_range(I b, I e) { return {b, e}; }\n\
                    template<class I> range<I> make_range(range<I> r) { return r; }\n\
                    template<class C> struct cycle {\n  \
                    int *bb() const { return nullptr; }\n  \
                    int *be() const { return nullptr; }\n  \
                    auto blocks() const { return legacy::make_range(bb(), be()); }\n};\n\
                    template<class N> void legalize(N &result) {\n  \
                    legacy::sort(result, [&](N &a, N &b) { return &a < &b; });\n}\n}\n";

fn k3_shapes(tag: &str, policy: &str) {
    let root = test_root(tag);
    let a = "#include \"h.h\"\nint a() { int x = 0; legacy::legalize(x); \
             return int(legacy::bit_ceil(5u)) - 8; }\n";
    let b = "#include \"h.h\"\nint b() { legacy::cycle<int> c; legacy::Keep k{0}; \
             return k.v + (c.blocks().b != nullptr); }\n";
    let summary = run_with_options(
        &root,
        "4",
        "int main() { return 0; }\n",
        policy,
        &[("h.h", K3_H), ("a.cpp", a), ("b.cpp", b)],
        &[],
    );
    assert_complete(&summary);
    let rounds = rounds(&summary);
    let classes: Vec<Value> = rounds.iter().flat_map(pass_classes).collect();
    assert!(
        classes.iter().any(|c| get_u64(c, "spell_rejected:anchor_unnamed") == Some(2)),
        "{tag}: {summary:?}"
    );
    let post: u64 = rounds.iter().filter_map(|r| get_u64(r, "m4.rq.cert.post")).sum();
    assert_eq!(post, 2, "{tag}: {summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    for line in [
        "+  acme::sort(result, [&](N &a, N &b)",
        "T(1) << acme::bit_width<T>(v - 1u)",
        "+  auto blocks() const { return acme::make_range(bb(), be()); }",
    ] {
        assert!(patch.contains(line), "{tag}: {line}\n{patch}");
    }
    wp343_compile_image(
        tag,
        &root.join("src"),
        &root.join("vfs.json"),
        &["a.cpp", "b.cpp"],
        &patch,
    );
}

#[test]
fn wp253_anchor_unnamed_shapes_move_in_a_whole_rename() {
    k3_shapes("wp253-k3-whole", "");
}

#[test]
fn wp253_anchor_unnamed_shapes_move_in_a_partial_move() {
    k3_shapes("wp253-k3-partial", "stay legacy::Keep\n");
}
