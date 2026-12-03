//! WP-234 (Design 227r P1): permanent end-to-end tests for lookup holds extracted from
//! Kiln's lookup-route records (`spec/migrate.md` §2.2 kind 7).
//!
//! Coverage:
//! - Part 1: every review-227 repro (`adl_hold_r1`…`r23`)
//! - Part 2: every Design 227r `cxx/` variant (`v1b`…`v15`, `kd1`)
//! - Part 3: every F1 §7 package-4 test (plus `multi_ns`)
//! - Part 4: Ruling #2 explicit content-keyed directive over-pin & implicit unnamed-ns tests
//! - Part 5: adversarial bug-class variants for **TL**, **VIA**, **UDIR**, and **PERINST**
//!
//! Every render case runs: converge + reference render + `clang++-19` pre/post compile, link,
//! and execute (exit 0) + `slip verify` (under `slip_cli`'s `relocate_render_verify`) + an
//! exact fact-level golden on `FACT_KIND_LOOKUP_HOLDS` rows (and `nm -C` symbol checks on
//! moved non-inline functions).

use super::*;

use slip_model::migrate::HoldClass;

/// Formats a [`UnitRef`] deterministically using ownership display names from `by_key`.
fn fmt_uref(by_key: &BTreeMap<Digest, String>, u: UnitRef) -> String {
    match u {
        UnitRef::Fixed => "fixed".to_owned(),
        UnitRef::Pinned => "pinned".to_owned(),
        UnitRef::Keyed(k) => {
            by_key.get(&k).cloned().unwrap_or_else(|| format!("key:{}", &k.to_string()[..8]))
        }
    }
}

fn fmt_class(c: HoldClass) -> &'static str {
    match c {
        HoldClass::HOp => "h_op",
        HoldClass::HImp => "h_imp",
        HoldClass::HRo => "h_ro",
        HoldClass::HEnt => "h_ent",
        HoldClass::HDep => "h_dep",
        HoldClass::HNamed => "h_named",
    }
}

/// Decodes every `FACT_KIND_LOOKUP_HOLDS` blob extracted for `done` into deterministic,
/// human-readable golden lines:
/// `"<rel_file> <class> holder=<h> routes=[<r1>, <r2>, ...]"`.
fn hold_rows_golden(done: &Done) -> Vec<String> {
    let names = done.fx.names();
    let mut by_key: BTreeMap<Digest, String> = BTreeMap::new();
    for (n, k) in names {
        by_key
            .entry(k)
            .and_modify(|cur| {
                if n.len() < cur.len() || (n.len() == cur.len() && n < *cur) {
                    cur.clone_from(&n);
                }
            })
            .or_insert(n);
    }
    let root_prefix = format!("{}/", done.fx.tree.root().to_string_lossy());
    let mut out = Vec::new();
    for obs in &done.fx.extracted {
        for (blob, _) in obs.blobs.values() {
            let Some(pl) = blob.row(FACT_KIND_LOOKUP_HOLDS) else { continue };
            let fact = LookupHoldsFact::from_bytes(pl).expect("decode lookup_holds");
            let file_str = String::from_utf8_lossy(&blob.file);
            let rel = file_str.strip_prefix(&root_prefix).unwrap_or(&file_str).to_owned();
            for HoldRow { class, holder, routes, .. } in fact.rows {
                let h = holder.map_or_else(|| "none".to_owned(), |u| fmt_uref(&by_key, u));
                let mut rs: Vec<String> = routes
                    .iter()
                    .map(|r| {
                        let f = fmt_uref(&by_key, r.found);
                        match &r.kind {
                            HoldRouteKind::AdlNs { bringers } => {
                                let mut bs: Vec<String> =
                                    bringers.iter().map(|&b| fmt_uref(&by_key, b)).collect();
                                bs.sort();
                                format!("adl_ns({f}, [{}])", bs.join(", "))
                            }
                            HoldRouteKind::OrdNs => format!("ord_ns({f})"),
                            HoldRouteKind::OrdUdir { directive } => {
                                format!("ord_udir({f}, {})", fmt_uref(&by_key, *directive))
                            }
                        }
                    })
                    .collect();
                rs.sort();
                out.push(format!(
                    "{rel} {} holder={h} routes=[{}]",
                    fmt_class(class),
                    rs.join(", ")
                ));
            }
        }
    }
    out.sort();
    out
}

/// Asserts exact equality between `hold_rows_golden(done)` and `expected` (sorted).
fn assert_hold_golden(tag: &str, done: &Done, expected: &[&str]) {
    let actual = hold_rows_golden(done);
    let mut exp: Vec<String> = expected.iter().map(|s| (*s).to_owned()).collect();
    exp.sort();
    assert_eq!(actual, exp, "{tag}: lookup_holds golden mismatch\n{}", done.summary());
}

/// Runs converge + render + clang++-19 compile/verify (`run`) AND links + runs pre/post (`link_run`).
fn run_full(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    mains: &[&str],
    policy: &str,
) -> Done {
    let done = run(tag, files, obs, policy);
    link_run(tag, &done, mains);
    done
}

/// Runs converge + render + clang++-19 compile/link/run (`link_run`) AND, under
/// `relocate_render_verify`, asserts directly via `verify_cli::try_verify` that `slip verify`
/// rejects with the exact expected sorted signature lines (WP-234 F3: removes stale `p1` pins
/// for `v1b` and `v9` while pinning the exact `changed` status verify produces).
fn run_full_expect_verify_rejected(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    mains: &[&str],
    policy: &str,
    expected_lines: &[&str],
) -> Done {
    let done = converge(tag, files, obs, policy);
    let root = done.fx.tree.root();
    let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
    let mut posts = Vec::new();
    for (rel, pre, marks) in &done.fx.sources {
        let post = render(&done, rel, pre, marks);
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
        posts.push(format!("--- {rel}\n{post}"));
    }
    let cc = compiler();
    for &(main, args) in obs {
        let (ok, diag) = clang(&cc, &pre_dir, main, args);
        assert!(ok, "{tag}: pre image of {main} failed to compile:\n{diag}");
        let (ok, diag) = clang(&cc, &post_dir, main, args);
        assert!(ok, "{tag}: post image of {main} failed to compile:\n{diag}\n{}", posts.join("\n"));
    }
    link_run(tag, &done, mains);
    if verify_target() {
        let kept = stayer_unit_ids(&done.out.stay_set, root, &pre_dir);
        let stays = policy_stays(policy);
        let img = verify_cli::Image {
            pre: &pre_dir,
            post: &post_dir,
            observers: obs,
            declared: "relocate legacy => :: acme\n",
            kept_keys: &kept,
            stays: &stays,
            std: "c++20",
        };
        let work = root.join("zz_verify");
        let outcome = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &img)
            .unwrap_or_else(|e| panic!("{tag}: try_verify failed: {e}"));
        let mut exp: Vec<String> = expected_lines.iter().map(|s| (*s).to_owned()).collect();
        exp.sort();
        match outcome {
            verify_cli::Outcome::Rejected(r) => {
                assert_eq!(
                    r.lines,
                    exp,
                    "{tag}: verify rejection signature mismatch\n{}\n{}",
                    r.text,
                    done.summary()
                );
            }
            other => panic!(
                "{tag}: expected verify Rejected({exp:?}), got {other:?}\n{}",
                done.summary()
            ),
        }
    }
    done
}

/// Like [`run_full`], with a custom `from => to` migration rule.
fn run_full_rule(
    tag: &str,
    from: &str,
    to: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    mains: &[&str],
    policy: &str,
) -> Done {
    let r = MigrateRule::parse(from, to).unwrap();
    let fx = Fixture::build_rule(tag, &r, files, obs);
    let done = converge_fx(tag, fx, policy);
    check_images(tag, &done, obs, policy);
    link_run(tag, &done, mains);
    done
}

/// Verifies with `nm -C` on the post-image executable (compiled with `-O0` so moved non-inline
/// functions remain visible symbols) that every `expected` demangled symbol substring is present.
fn assert_nm_post(tag: &str, done: &Done, mains: &[&str], expected: &[&str]) {
    let cc = compiler();
    let post_dir = done.fx.tree.root().join("zz_post");
    let bin = post_dir.join("nm_check.out");
    let st = std::process::Command::new(&cc)
        .args(["-std=c++20", "-O0", "-Wno-everything"])
        .arg(format!("-I{}", post_dir.display()))
        .arg(format!("-I{}/dep", post_dir.display()))
        .args(mains.iter().map(|m| post_dir.join(m)))
        .arg("-o")
        .arg(&bin)
        .output()
        .expect("compile nm_check.out");
    assert!(
        st.status.success(),
        "{tag}: nm_check compile failed:\n{}",
        String::from_utf8_lossy(&st.stderr)
    );
    let nm = std::process::Command::new("nm").args(["-C"]).arg(&bin).output().expect("run nm -C");
    assert!(nm.status.success(), "{tag}: nm failed");
    let syms = String::from_utf8_lossy(&nm.stdout);
    for needle in expected {
        assert!(
            syms.contains(needle),
            "{tag}: expected moved symbol `{needle}` in `nm -C` output:\n{syms}"
        );
    }
}

const X_EXT: &str =
    "namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";

const F1_X: &str = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
    using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
    enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";

// ===================================================================================
// Part 1: Review-227 repros (Design 227r §5: adl_hold_r1 … adl_hold_r23)
// ===================================================================================

/// R-1 (TL): defaulted comparison's member-wise `==` (token-less `DefaultedCmpMember`)
/// reaches `ext::operator==` via `using ::ext::operator==;` in `legacy`.
#[test]
fn adl_hold_r1_defaulted_eq() {
    let x = format!(
        "{X_EXT}namespace ext {{\nconstexpr bool operator==($(legacy::F), $(legacy::F)) {{ return true; }}\n}}\n\
         namespace legacy {{\nusing ::ext::operator==;\n}}\n"
    );
    let m = "#include \"x.h\"\nstruct S { $(legacy::F) f; bool operator==(const S &) const = default; };\n\
             int main() { return (S{$(legacy::fx|~x.h:fx =:legacy::fx)} == S{$(legacy::fy|~x.h:fy =:legacy::fy)} ? 0 : 1) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_r1",
        &[("x.h", &x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r1",
        &r,
        &["m.cpp h_imp holder=none routes=[adl_ns(legacy::operator==, [legacy::F])]"],
    );
    assert!(
        stays_either(&r, "legacy::F") && stays_either(&r, "legacy::operator=="),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());
}

/// R-2 (TL): `co_await legacy::fx` selects `ext::operator co_await` via token-less
/// `OperatorCoAwait` through `using ::ext::operator co_await;`.
#[test]
fn adl_hold_r2_co_await() {
    let x = format!(
        "#include <coroutine>\n\
         template <int N> struct Aw {{ bool await_ready() noexcept {{ return true; }} void await_suspend(std::coroutine_handle<>) noexcept {{}} int await_resume() noexcept {{ return N; }} }};\n\
         template <class E> requires __is_enum(E) Aw<1> operator co_await(E) {{ return {{}}; }}\n\
         {X_EXT}namespace ext {{\ninline Aw<0> operator co_await($(legacy::F)) {{ return {{}}; }}\n}}\n\
         namespace legacy {{\nusing ::ext::operator co_await;\n}}\n"
    );
    let m = "#include \"x.h\"\n\
             struct Task { struct promise_type { int r = 7; Task get_return_object() { return Task{std::coroutine_handle<promise_type>::from_promise(*this)}; } std::suspend_never initial_suspend() noexcept { return {}; } std::suspend_always final_suspend() noexcept { return {}; } void return_value(int v) { r = v; } void unhandled_exception() {} }; std::coroutine_handle<promise_type> h; };\n\
             Task go() { co_return co_await $(legacy::fx|~x.h:fx =:legacy::fx); }\n\
             int main() { return go().h.promise().r + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_r2",
        &[("x.h", &x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r2",
        &r,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator co_await, [legacy::F])]"],
    );
    assert!(
        stays_either(&r, "legacy::F") && stays_either(&r, "legacy::operator co_await"),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());
}

/// R-3 (TL): range-for's implicit `__begin != __end` (token-less `RangeNe`) selects
/// `ext::operator!=` through `using ::ext::operator!=;`.
#[test]
fn adl_hold_r3_range_for_ne() {
    let x = "namespace legacy {\nstruct It { int *p; int operator*() const { return *p; } It &operator++() { ++p; return *this; } operator int *() const { return p; } };\n\
             struct R { int a[2]; It begin() { return It{a}; } It end() { return It{a + 2}; } };\nstruct K { int v; };\n}\n\
             namespace ext {\ninline bool operator!=($(legacy::It) a, $(legacy::It) b) { return a.p + 1 != b.p; }\n}\n\
             namespace legacy {\nusing ::ext::operator!=;\n}\n";
    let m = "#include \"x.h\"\nint main() { $(legacy::R) r{{3, 4}}; int s = 0; for (int v : r) s += v; return (s == 3 ? 0 : 1) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_r3",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::It\nstay legacy::R\n",
    );
    assert_hold_golden(
        "adl_hold_r3",
        &r,
        &["m.cpp h_imp holder=none routes=[adl_ns(legacy::operator!=, [legacy::It])]"],
    );
    assert!(
        stays_either(&r, "legacy::It") && stays_either(&r, "legacy::operator!="),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());
}

/// R-4 (generic lambda) and R-5 (member function template of class template): F1 through
/// `SpecRef` rows.
#[test]
fn adl_hold_r4_r5_generic_lambda_and_member_template() {
    let m4 = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
              int main() { auto l = [](auto a, auto b) { return pick(a | b); }; return l($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r4 = run_full(
        "adl_hold_r4",
        &[("x.h", F1_X), ("m.cpp", m4)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r4",
        &r4,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]"],
    );
    assert!(
        stays_either(&r4, "legacy::operator|") && !stays_either(&r4, "legacy::K"),
        "{}",
        r4.summary()
    );

    let m5 = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
              template <class T> struct W { template <class U> static int go(U a, U b) { return pick(a | b); } };\n\
              int main() { return W<int>::go($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r5 = run_full(
        "adl_hold_r5",
        &[("x.h", F1_X), ("m.cpp", m5)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r5",
        &r5,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]"],
    );
    assert!(
        stays_either(&r5, "legacy::operator|") && !stays_either(&r5, "legacy::K"),
        "{}",
        r5.summary()
    );
}

/// R-6 & R-7 (F1 §7 `rewritten`): `!=` rewritten to `using ::ext::operator==;` and
/// `<` rewritten to `using ::ext::operator<=>;`.
#[test]
fn adl_hold_r6_r7_rewritten_ops() {
    let x6 = format!(
        "{X_EXT}namespace ext {{\nconstexpr bool operator==($(legacy::F), $(legacy::F)) {{ return true; }}\n}}\n\
         namespace legacy {{\nusing ::ext::operator==;\n}}\n"
    );
    let m6 = "#include \"x.h\"\nint main() { return ($(legacy::fx|~x.h:fx =:legacy::fx) != $(legacy::fy|~x.h:fy =:legacy::fy) ? 1 : 0) + $(legacy::K){}.v; }\n";
    let r6 = run_full(
        "adl_hold_r6",
        &[("x.h", &x6), ("m.cpp", m6)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r6",
        &r6,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator==, [legacy::F])]"],
    );
    assert!(
        stays_either(&r6, "legacy::operator==") && !stays_either(&r6, "legacy::K"),
        "{}",
        r6.summary()
    );

    let x7 = "#include <compare>\nnamespace legacy {\nstruct P { int v; operator int() const { return v; } };\nstruct K { int v; };\n}\n\
              namespace ext {\ninline std::strong_ordering operator<=>($(legacy::P) a, $(legacy::P) b) { return b.v <=> a.v; }\n}\n\
              namespace legacy {\nusing ::ext::operator<=>;\n}\n";
    let m7 = "#include \"x.h\"\nint main() { return ($(legacy::P){1} < $(legacy::P){2} ? 1 : 0) + $(legacy::K){}.v; }\n";
    let r7 = run_full(
        "adl_hold_r7",
        &[("x.h", x7), ("m.cpp", m7)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::P\n",
    );
    assert_hold_golden(
        "adl_hold_r7",
        &r7,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator<=>, [legacy::P])]"],
    );
    assert!(
        stays_either(&r7, "legacy::operator<=>") && !stays_either(&r7, "legacy::K"),
        "{}",
        r7.summary()
    );
}

/// R-8 (UDIR; kills mutant 5): ordinary route through a using-directive (`H` in `legacy::b`
/// finds `using ::ext::ops::operator|;` in `legacy::a` through `using namespace a;`).
/// Under Ruling #2, the explicit content-keyed directive is `UnitRef::Pinned` with an
/// `unkeyed_by_text` pin on `b`'s opening, emitting `ord_udir(legacy::a::operator|, pinned)`.
#[test]
fn adl_hold_r8_directive_operator() {
    let x = "namespace ext {\nenum E : unsigned { ex = 1, ey = 2 };\nnamespace ops { constexpr E operator|(E, E) { return E(0); } }\n}\n\
             namespace legacy {\nnamespace a {\nstruct Z {};\nusing ::ext::ops::operator|;\n}\n\
             namespace b {\nusing namespace a;\n\
             struct H { int v = int(unsigned(ext::ex | ext::ey)); };\n}\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::b::H|legacy::b::H){}.v; }\n";
    let r = run_full(
        "adl_hold_r8",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::b::H\nstay legacy::a::Z\n",
    );
    assert_hold_golden(
        "adl_hold_r8",
        &r,
        &["x.h h_op holder=legacy::b::H routes=[ord_udir(legacy::a::operator|, pinned)]"],
    );
    assert!(
        stays_either(&r, "legacy::b::H") && stays_either(&r, "legacy::a::operator|"),
        "{}",
        r.summary()
    );
}

/// R-9 (UDIR + `SpecRef`; kills mutant 3): dependent operator found through `using namespace a;`.
#[test]
fn adl_hold_r9_directive_dependent() {
    let x = "namespace ext {\nenum E : unsigned { ex = 1, ey = 2 };\nnamespace ops { constexpr E operator|(E, E) { return E(0); } }\n}\n\
             namespace legacy {\nnamespace a {\nstruct Z {};\nusing ::ext::ops::operator|;\n}\n\
             namespace b {\nusing namespace a;\n\
             template <class T> struct H { static int go(T x, T y) { return int(unsigned(x | y)); } };\n}\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::b::H|legacy::b::H)<ext::E>::go(ext::ex, ext::ey); }\n";
    let r = run_full(
        "adl_hold_r9",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::b::H\nstay legacy::a::Z\n",
    );
    assert_hold_golden(
        "adl_hold_r9",
        &r,
        &["x.h h_op holder=legacy::b::H routes=[ord_udir(legacy::a::operator|, pinned)]"],
    );
    assert!(
        stays_either(&r, "legacy::b::H") && stays_either(&r, "legacy::a::operator|"),
        "{}",
        r.summary()
    );
}

/// R-10 (F1 §7 `inline_ns`): using-declaration in inline `legacy::v1` with bringer in `legacy`,
/// and the reverse.
#[test]
fn adl_hold_r10_inline_ns() {
    let x1 = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
              inline namespace v1 {\nusing $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n}\n\
              enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r1 = run_full(
        "adl_hold_r10_a",
        &[("x.h", x1), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r10_a",
        &r1,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]"],
    );
    assert!(
        stays_either(&r1, "legacy::F")
            && stays_either(&r1, "legacy::operator|")
            && !stays_either(&r1, "legacy::K"),
        "{}",
        r1.summary()
    );

    let x2 = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
              using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
              inline namespace v1 {\nenum F : unsigned { fx = 1, fy = 2 };\n}\nstruct K { int v; };\n}\n";
    let m2 = "#include \"x.h\"\nint pick($(legacy::F|legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
              int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r2 = run_full(
        "adl_hold_r10_b",
        &[("x.h", x2), ("m.cpp", m2)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r10_b",
        &r2,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]"],
    );
    assert!(
        stays_either(&r2, "legacy::F")
            && stays_either(&r2, "legacy::operator|")
            && !stays_either(&r2, "legacy::K"),
        "{}",
        r2.summary()
    );
}

/// R-11 (reopened), R-12 (F1 §7 `template_arg`), R-13 (dependent two types), R-14 (overload),
/// R-15 (UDL nested), and R-23 (redeclared target).
#[test]
fn adl_hold_r11_r15_and_r23_shapes() {
    // R-11: reopened namespace.
    let x11 = "namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n\
               namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
               using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n}\n";
    let m11 = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
               int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r11 = run_full(
        "adl_hold_r11",
        &[("x.h", x11), ("m.cpp", m11)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r11",
        &r11,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]"],
    );
    assert!(!stays_either(&r11, "legacy::K"), "{}", r11.summary());

    // R-12 (F1 §7 `template_arg`): bringer is template argument `legacy::F` in `ext::Box<legacy::F>`.
    let x12 = "namespace ext {\ntemplate <class T> struct Box { T t; };\n}\n\
               namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n\
               namespace ext2 {\nconstexpr int operator|(ext::Box<$(legacy::F)>, ext::Box<$(legacy::F)>) { return 0; }\n}\n\
               namespace legacy {\nusing ::ext2::operator|;\n}\n";
    let m12 = "#include \"x.h\"\ntemplate <class T> constexpr int operator|(ext::Box<T>, ext::Box<T>) { return 1; }\n\
               int use() { return ext::Box<$(legacy::F)>{} | ext::Box<$(legacy::F)>{}; }\n\
               int main() { return use() + $(legacy::K){}.v; }\n";
    let r12 = run_full(
        "adl_hold_r12_targ",
        &[("x.h", x12), ("m.cpp", m12)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r12_targ",
        &r12,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]"],
    );
    assert!(
        stays_either(&r12, "legacy::operator|") && !stays_either(&r12, "legacy::K"),
        "{}",
        r12.summary()
    );

    // R-13: dependent call instantiated with staying `F` and moving `G` -> `G` stays via `S4Adl`.
    let x13 = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
               using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
               enum F : unsigned { fx = 1, fy = 2 };\nenum G : unsigned { gx = 1, gy = 2 };\nstruct K { int v; };\n}\n";
    let m13 = "#include \"x.h\"\nint pick($(legacy::F)) { return 0; }\nint pick($(legacy::G)) { return 0; }\nint pick(unsigned) { return 1; }\n\
               template <class T> int g(T a, T b) { return pick(a | b); }\n\
               int main() { return g($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy)) + g($(legacy::gx|~x.h:gx =:legacy::gx), $(legacy::gy|~x.h:gy =:legacy::gy)) + $(legacy::K){}.v; }\n";
    let r13 = run_full(
        "adl_hold_r13",
        &[("x.h", x13), ("m.cpp", m13)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r13",
        &r13,
        &[
            "m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]",
            "m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::G])]",
        ],
    );
    assert!(
        stays_either(&r13, "legacy::G") && !stays_either(&r13, "legacy::K"),
        "{}",
        r13.summary()
    );

    // R-14: overload set via `using`, only `combine(F)` reached by ADL.
    let x14 = "namespace legacy {\nenum F : unsigned { fx = 1 };\nstruct K { int v; };\n}\n\
               namespace ext {\nconstexpr int combine($(legacy::F)) { return 0; }\nconstexpr int combine(double) { return 5; }\n}\n\
               namespace legacy {\nusing ::ext::combine;\n}\n";
    let m14 = "#include \"x.h\"\ntemplate <class T> constexpr int combine(T) { return 1; }\n\
               int main() { return combine($(legacy::fx|~x.h:fx =:legacy::fx)) + $(legacy::K){}.v; }\n";
    let r14 = run_full(
        "adl_hold_r14",
        &[("x.h", x14), ("m.cpp", m14)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r14",
        &r14,
        &["m.cpp h_ent holder=none routes=[adl_ns(legacy::combine, [legacy::F])]"],
    );
    assert!(
        stays_either(&r14, "legacy::combine") && !stays_either(&r14, "legacy::K"),
        "{}",
        r14.summary()
    );

    // R-15: UDL found by ordinary lookup from enclosed namespace `legacy::sub`.
    let x15 = "constexpr int operator\"\"_k(unsigned long long) { return 1; }\n\
               namespace ext { constexpr int operator\"\"_k(unsigned long long) { return 0; } }\n\
               namespace legacy {\nusing ::ext::operator\"\"_k;\nnamespace sub {\nstruct H { int v = 42_k; };\n}\nstruct K { int v; };\n}\n";
    let m15 = "#include \"x.h\"\nint main() { return $(legacy::sub::H|legacy::sub::H){}.v + $(legacy::K){}.v; }\n";
    let r15 = run_full(
        "adl_hold_r15",
        &[("x.h", x15), ("m.cpp", m15)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::sub::H\n",
    );
    assert_hold_golden(
        "adl_hold_r15",
        &r15,
        &["x.h h_op holder=legacy::sub::H routes=[ord_ns(legacy::operator\"\"_k)]"],
    );
    assert!(
        stays_either(&r15, "legacy::operator\"\"_k") && !stays_either(&r15, "legacy::K"),
        "{}",
        r15.summary()
    );

    // R-23: redeclared target in `ext`; call resolves to redeclaration, shadow names `using`.
    let x23 = "namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n\
               namespace ext {\nconstexpr int combine($(legacy::F), $(legacy::F));\n}\n\
               namespace legacy {\nusing ::ext::combine;\n}\n\
               namespace ext {\nconstexpr int combine($(legacy::F), $(legacy::F)) { return 0; }\n}\n";
    let m23 = "#include \"x.h\"\ntemplate <class T> constexpr int combine(T, T) { return 1; }\n\
               int main() { return combine($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r23 = run_full(
        "adl_hold_r23",
        &[("x.h", x23), ("m.cpp", m23)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_r23",
        &r23,
        &["m.cpp h_ent holder=none routes=[adl_ns(legacy::combine, [legacy::F])]"],
    );
    assert!(
        stays_either(&r23, "legacy::combine") && !stays_either(&r23, "legacy::K"),
        "{}",
        r23.summary()
    );
}

/// R-16 (VIA; kills mutants 1 & 8): named call in a class of `legacy` found by ordinary lookup
/// through `using ::ext::combine;` (outside target).
#[test]
fn adl_hold_r16_named_outside_target_class() {
    let x = "template <class T> constexpr int combine(T) { return 1; }\n\
             namespace ext { constexpr int combine(double) { return 0; } }\n\
             namespace legacy {\nusing ::ext::combine;\nstruct H { int v = combine(1.0); };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::H){}.v + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_r16",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::H\n",
    );
    assert_hold_golden(
        "adl_hold_r16",
        &r,
        &["x.h h_ent holder=legacy::H routes=[ord_ns(legacy::combine)]"],
    );
    assert!(
        stays_either(&r, "legacy::H") && stays_either(&r, "legacy::combine"),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());
}

/// R-17 (VIA; kills mutant 8): same as R-16 with a function holder, plus `nm` check on moved `k()`.
#[test]
fn adl_hold_r17_named_outside_target_fn() {
    let x = "template <class T> constexpr int combine(T) { return 1; }\n\
             namespace ext { constexpr int combine(double) { return 0; } }\n\
             namespace legacy {\nusing ::ext::combine;\nint h() { return combine(1.0); }\nint moved_k() { return 0; }\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::h|legacy::h)() + $(legacy::moved_k|legacy::moved_k)(); }\n";
    let r = run_full(
        "adl_hold_r17",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::h\n",
    );
    assert_hold_golden(
        "adl_hold_r17",
        &r,
        &["x.h h_ent holder=legacy::h() routes=[ord_ns(legacy::combine)]"],
    );
    assert!(
        stays_either(&r, "legacy::h") && stays_either(&r, "legacy::combine"),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::moved_k"), "moved_k over-stays:\n{}", r.summary());
    assert_nm_post("adl_hold_r17", &r, &["m.cpp"], &["acme::moved_k()", "legacy::h()"]);
}

/// R-18 (Amendment A3): inline root `outer::legacy => outer::acme`; bringer `outer::F` is
/// outside the root, so `using detail::operator|;` inside the root gets `adl_ns(using, [fixed])`
/// and stays via `S4Adl`, while `K` moves.
#[test]
fn adl_hold_r18_a3_bringer_outside() {
    let x = "namespace outer {\nenum F : unsigned { fx = 1, fy = 2 };\ninline namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:outer::legacy::detail)::operator|;\nstruct K { int v; };\n}\n}\n";
    let m = "#include \"x.h\"\nint pick(outer::F) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick(outer::fx | outer::fy) + $(outer::K|outer::K){}.v; }\n";
    let r = run_full_rule(
        "adl_hold_r18",
        "outer::legacy",
        "outer::acme",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden(
        "adl_hold_r18",
        &r,
        &["m.cpp h_op holder=none routes=[adl_ns(outer::operator|, [fixed])]"],
    );
    assert!(stays_either(&r, "outer::operator|"), "A3: using-decl must stay:\n{}", r.summary());
    assert!(!stays_either(&r, "outer::K"), "K over-stays:\n{}", r.summary());
}

/// R-19 (A3 reverse): `using detail::operator|;` is in `outer` (`fixed`), `F` is in inline root
/// `outer::legacy => outer::acme`. `adl_ns(fixed, [F])` keeps `F` via `S4Adl`.
#[test]
fn adl_hold_r19_a3_found_outside() {
    let x = "namespace outer {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using detail::operator|;\ninline namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n}\n";
    let m = "#include \"x.h\"\nint pick($(outer::F|outer::F)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(outer::fx|~x.h:fx =:outer::fx) | $(outer::fy|~x.h:fy =:outer::fy)) + $(outer::K|outer::K){}.v; }\n";
    let r = run_full_rule(
        "adl_hold_r19",
        "outer::legacy",
        "outer::acme",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay outer::K\n",
    );
    assert_hold_golden(
        "adl_hold_r19",
        &r,
        &["m.cpp h_op holder=none routes=[adl_ns(fixed, [outer::F])]"],
    );
    assert!(stays_either(&r, "outer::F") && stays_either(&r, "outer::K"), "{}", r.summary());
}

/// R-20 (VIA + `SpecRef`; kills mutant 3): named call in a class of `legacy` to a function
/// template brought by `using ::ext::combine;`.
#[test]
fn adl_hold_r20_named_outside_target_spec() {
    let x = "template <class T> constexpr int combine(T) { return 1; }\n\
             namespace ext { template <class T> constexpr int combine(T) { return 0; } }\n\
             namespace legacy {\nusing ::ext::combine;\nstruct H { int v = combine(1.0); };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::H){}.v + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_r20",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::H\n",
    );
    assert_hold_golden(
        "adl_hold_r20",
        &r,
        &["x.h h_ent holder=legacy::H routes=[ord_ns(legacy::combine)]"],
    );
    assert!(
        stays_either(&r, "legacy::H") && stays_either(&r, "legacy::combine"),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());
}

/// R-21 (`REF_GROUP`; kills mutant 14): literal operator in a decl-specifier shared by two
/// declarators `a, b`; staying `b` holds `using ::ext::operator""_k;`.
#[test]
fn adl_hold_r21_decl_group() {
    let x = "constexpr int operator\"\"_k(unsigned long long) { return 1; }\n\
             namespace ext { constexpr long operator\"\"_k(unsigned long long) { return 0; } }\n\
             namespace legacy {\nusing ::ext::operator\"\"_k;\nnamespace sub {\ninline decltype(42_k) a = 0, b = 0;\n}\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return (sizeof($(legacy::sub::b|legacy::sub::b)) == sizeof(long) ? 0 : 1) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_r21",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::sub::b\n",
    );
    assert_hold_golden(
        "adl_hold_r21",
        &r,
        &[
            "x.h h_op holder=legacy::sub::a routes=[ord_ns(legacy::operator\"\"_k)]",
            "x.h h_op holder=legacy::sub::b routes=[ord_ns(legacy::operator\"\"_k)]",
        ],
    );
    assert!(
        stays_either(&r, "legacy::sub::b") && stays_either(&r, "legacy::operator\"\"_k"),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());
}

/// R-22 (Design 227r §2.6 rule 6; kills mutant 12): ADL bringer is a closure owned by
/// namespace text (`Holder::Text`) -> fails closed with `lookup_unknown:`.
#[test]
fn adl_hold_r22_ownerless_closure() {
    let x = "namespace ext { template <class T> constexpr int tag(T) { return 0; } }\n\
             namespace legacy {\nusing ::ext::tag;\nstatic_assert(tag([] {}) == 0);\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return legacy::K{}.v; }\n";
    let err = Fixture::try_build("adl_hold_r22", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"))
        .err()
        .expect("ADL through a Holder::Text closure must fail closed");
    assert!(err.starts_with("lookup_unknown:"), "expected lookup_unknown, got: {err}");
}

// ===================================================================================
// Part 2: Design 227r `cxx/` variants (v1b … v15, kd1)
// ===================================================================================

/// `v1b` (PERINST; kills mutant 10; WP-234 F3): `bits` is only instantiated with `unsigned`
/// (built-in `&` -> no hold on `bits`). Staying `legacy::bits` MUST NOT hold
/// `using detail::operator&;` or `F` — both move cleanly to `acme`! Because `slip_digest`
/// digests the pattern's definition-context found set, `slip verify` reports `changed` on the
/// template pattern `legacy::bits` (asserted directly here, not in `relocate_render.p1`).
#[test]
fn adl_hold_v1b_perinst_builtin_only() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator&(E a, E b) { return E(unsigned(a) & unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator&:legacy::detail)::operator&;\n\
             enum F : unsigned { fx = 1, fy = 3 };\n\
             template <class T> constexpr T bits(T a, T b) { return a & b; }\n\
             int moved_fn() { return 0; }\n}\n";
    let m = "#include \"x.h\"\nint main() { return ($(legacy::bits)(1u, 3u) == 1u ? 0 : 1) + int(unsigned($(legacy::fx|~x.h:fx =:legacy::fx) & $(legacy::fy|~x.h:fy =:legacy::fy))) - 1 + $(legacy::moved_fn)(); }\n";
    let r = run_full_expect_verify_rejected(
        "adl_hold_v1b",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::bits\n",
        &[
            "finding changed 1 template <class> type-parameter-0-0 legacy::bits(type-parameter-0-0, type-parameter-0-0)",
            "observers mismatch=1",
            "verdict not_verified",
        ],
    );
    assert_hold_golden(
        "adl_hold_v1b",
        &r,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator&, [legacy::F])]"],
    );
    assert!(stays_either(&r, "legacy::bits"), "{}", r.summary());
    assert!(
        !stays_either(&r, "legacy::operator&"),
        "PERINST: using-decl must NOT be held by builtin bits<unsigned>:\n{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::F"), "PERINST: F must move:\n{}", r.summary());
    assert_nm_post("adl_hold_v1b", &r, &["m.cpp"], &["acme::moved_fn()"]);
}

/// `v1_sr` (PERINST): `both<unsigned>` is built-in (no hold); `both<F>` gets `h_op` with both
/// `adl_ns(using, [F])` and `ord_ns(using, both)`. Under `stay legacy::F`, `using` stays with
/// `F` while `both` moves (disjunction satisfied by `adl_ns`)!
#[test]
fn adl_hold_v1_sr_perinst_both() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator&(E a, E b) { return E(unsigned(a) & unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator&:legacy::detail)::operator&;\n\
             enum F : unsigned { fx = 1, fy = 3 };\n\
             template <class T> constexpr T both(T a, T b) { return a & b; }\n\
             struct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return $(legacy::both)(1u, 3u) == 1u ? pick($(legacy::both)($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy))) + $(legacy::K){}.v : 2; }\n";
    let r = run_full(
        "adl_hold_v1_sr",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\nstay legacy::both\n",
    );
    assert_hold_golden(
        "adl_hold_v1_sr",
        &r,
        &[
            "x.h h_op holder=legacy::both routes=[adl_ns(legacy::operator&, [legacy::F]), ord_ns(legacy::operator&)]",
        ],
    );
    assert!(
        stays_either(&r, "legacy::F")
            && stays_either(&r, "legacy::both")
            && stays_either(&r, "legacy::operator&"),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());
}

/// `v2` (TL): structured binding `get<0>`, `get<1>` through `using ::ext::get;`.
#[test]
fn adl_hold_v2_get_structured_binding() {
    let x = "namespace legacy { struct P { int a, b; }; struct K { int v; }; }\n\
             namespace ext { template <int I> int get(const $(legacy::P) &p) { return I ? p.b : p.a; } }\n\
             namespace std {\n  template <class T> struct tuple_size;\n  template <int I, class T> struct tuple_element;\n\
               template <> struct tuple_size<$(legacy::P)> { static const int value = 2; };\n\
               template <int I> struct tuple_element<I, $(legacy::P)> { using type = int; };\n}\n\
             namespace legacy { using ::ext::get; }\n";
    let m = "#include \"x.h\"\nint main() { auto [x, y] = $(legacy::P){0, 7}; return x + (y == 7 ? 0 : 1) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_v2",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::P\n",
    );
    assert_hold_golden(
        "adl_hold_v2",
        &r,
        &["m.cpp h_imp holder=none routes=[adl_ns(legacy::get, [legacy::P])]"],
    );
    assert!(
        stays_either(&r, "legacy::P")
            && stays_either(&r, "legacy::get")
            && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// `v3` (TL): range-for `begin`/`end` through `using ::ext::begin; using ::ext::end;`.
#[test]
fn adl_hold_v3_begin_end_range_for() {
    let x = "namespace legacy { struct R { int a[2]; }; struct K { int v; }; }\n\
             namespace ext { inline int *begin($(legacy::R) &r) { return r.a; } inline int *end($(legacy::R) &r) { return r.a + 2; } }\n\
             namespace legacy { using ::ext::begin; using ::ext::end; }\n";
    let m = "#include \"x.h\"\nint main() { $(legacy::R) r{{3, 4}}; int s = 0; for (int v : r) s += v; return (s == 7 ? 0 : 1) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_v3",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::R\n",
    );
    assert_hold_golden(
        "adl_hold_v3",
        &r,
        &[
            "m.cpp h_imp holder=none routes=[adl_ns(legacy::begin, [legacy::R])]",
            "m.cpp h_imp holder=none routes=[adl_ns(legacy::end, [legacy::R])]",
        ],
    );
    assert!(
        stays_either(&r, "legacy::begin")
            && stays_either(&r, "legacy::end")
            && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// `v4` (TL + Kiln WP-3957 at `ad39b2f43`): defaulted `operator==` found by ORDINARY lookup
/// through `using ::ext::ops::operator==;`! With WP-3957's `TokenLessSelection.holder` and
/// complete `DefaultedCmpMember` routes, `v4` is HELD (`h_imp`, `ord_ns(using, S)`) instead
/// of failing closed `lookup_unknown`.
#[test]
fn adl_hold_v4_defaulted_cmp_ordinary() {
    let x = "namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr bool operator==(E, E) { return true; } } }\n\
             namespace legacy {\nusing ::ext::ops::operator==;\nstruct S { ext::E f; bool operator==(const S &) const = default; };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return ($(legacy::S){ext::ex} == $(legacy::S){ext::ey} ? 0 : 1) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_v4",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::S\n",
    );
    assert_hold_golden(
        "adl_hold_v4",
        &r,
        &["x.h h_imp holder=legacy::S routes=[ord_ns(legacy::operator==)]"],
    );
    assert!(
        stays_either(&r, "legacy::S")
            && stays_either(&r, "legacy::operator==")
            && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// `v5` (UDIR 2-hop chain; kills mutant 9): two-hop explicit using-directive chain fails
/// closed with `lookup_unknown:` (Design 227r §7 item 4b).
#[test]
fn adl_hold_v5_udir_chain_fails_closed() {
    let x = "namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr E operator|(E, E) { return E(0); } } }\n\
             namespace legacy { namespace a { using ::ext::ops::operator|; } namespace c { using namespace a; }\n\
             namespace b { using namespace c; struct H { int v = int(unsigned(ext::ex | ext::ey)); }; } struct K { int v; }; }\n";
    let m = "#include \"x.h\"\nint main() { return legacy::b::H{}.v + legacy::K{}.v; }\n";
    let err = Fixture::try_build("adl_hold_v5", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"))
        .err()
        .expect("2-hop using-directive chain must fail closed");
    assert!(err.starts_with("lookup_unknown:"), "expected lookup_unknown, got: {err}");
}

/// `v6`, `v6m`, `v6n` (Design 227r §2.4 bold test, all three ways; kills mutants 6 & 7):
/// - `v6` (`legacy => acme`, found at TU): bold test passes -> 0 hold rows, `H` moves!
/// - `v6m` (`outer::legacy => outer::acme`, found in `outer`): bold test passes -> 0 hold rows, `H` moves!
/// - `v6n` (`outer::legacy => acme`, found in `outer`): bold test fails -> `ord_ns(fixed, H)`, `H` stays!
#[test]
fn adl_hold_v6_v6m_v6n_bold_test() {
    // v6: TU scope passes bold test (no hold rows, H moves).
    let x6 = "namespace ext { enum E : unsigned { ex = 1, ey = 2 }; }\n\
              constexpr ext::E operator|(ext::E, ext::E) { return ext::E(0); }\n\
              int gf(double) { return 0; }\n\
              namespace legacy { struct H { int v = int(unsigned(ext::ex | ext::ey)) + gf(1.0); }; struct K { int v; }; }\n";
    let m6 = "#include \"x.h\"\nint main() { return $(legacy::H){}.v + $(legacy::K){}.v; }\n";
    let r6 = run_full("adl_hold_v6", &[("x.h", x6), ("m.cpp", m6)], &one("m.cpp"), &["m.cpp"], "");
    assert_hold_golden("adl_hold_v6", &r6, &[]);
    assert!(!stays_either(&r6, "legacy::H") && !stays_either(&r6, "legacy::K"), "{}", r6.summary());

    // v6m: `outer` is a proper prefix of `to = outer::acme` -> bold test passes (0 rows, H moves).
    let x6m = "namespace ext { enum E : unsigned { ex = 1, ey = 2 }; }\n\
               namespace outer { constexpr ext::E operator|(ext::E, ext::E) { return ext::E(0); }\n\
               namespace legacy { struct H { int v = int(unsigned(ext::ex | ext::ey)); }; struct K { int v; }; } }\n";
    let m6m = "#include \"x.h\"\nint main() { return $(outer::legacy::H){}.v + $(outer::legacy::K){}.v; }\n";
    let r6m = run_full_rule(
        "adl_hold_v6m",
        "outer::legacy",
        "outer::acme",
        &[("x.h", x6m), ("m.cpp", m6m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden("adl_hold_v6m", &r6m, &[]);
    assert!(!stays_either(&r6m, "outer::legacy::H"), "v6m: H must move:\n{}", r6m.summary());

    // v6n: `outer` is NOT a prefix of `to = acme` -> bold test fails -> `ord_ns(fixed, H)` keeps `H`!
    let x6n = "namespace ext { enum E : unsigned { ex = 1, ey = 2 }; }\n\
               namespace outer { constexpr ext::E operator|(ext::E, ext::E) { return ext::E(0); } }\n\
               namespace outer::legacy { struct H { int v = int(unsigned(ext::ex | ext::ey)); }; struct K { int v; }; }\n";
    let m6n = "#include \"x.h\"\nint main() { return $(outer::legacy::H){}.v + $(outer::legacy::K){}.v; }\n";
    let r6n = run_full_rule(
        "adl_hold_v6n",
        "outer::legacy",
        "acme",
        &[("x.h", x6n), ("m.cpp", m6n)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden(
        "adl_hold_v6n",
        &r6n,
        &["x.h h_op holder=outer::legacy::H routes=[ord_ns(fixed)]"],
    );
    assert!(stays_either(&r6n, "outer::legacy::H"), "v6n: H must stay:\n{}", r6n.summary());
    assert!(!stays_either(&r6n, "outer::legacy::K"), "v6n: K must move:\n{}", r6n.summary());
}

/// `v7` (F1 §7 `both_routes` + Design 227r §2.5 `static_assert` holder):
/// - `H` has BOTH `adl_ns(using, [F])` and `ord_ns(using, H)`: under `stay legacy::H`, `F`
///   and `using` MOVE together (disjunction satisfied by `adl_ns`)!
/// - `static_assert` is content-keyed and ALSO has an `adl_ns` route, so §2.5 drops its
///   ordinary route and writes ADL-only `adl_ns(using, [F])` without pinning the opening!
#[test]
fn adl_hold_v7_both_routes_and_static_assert() {
    let x = "namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\n\
             namespace detail { constexpr F operator|(F, F) { return F(0); } }\n\
             using $(detail|~x.h:constexpr F operator|:legacy::detail)::operator|;\n\
             struct H { int v = int(unsigned($(fx|~x.h:fx =:legacy::fx) | $(fy|~x.h:fy =:legacy::fy))); };\n\
             static_assert(unsigned($(fx|~x.h:fx =:legacy::fx) | $(fy|~x.h:fy =:legacy::fy)) == 0);\n\
             struct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::H){}.v + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_v7",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::H\n",
    );
    assert_hold_golden(
        "adl_hold_v7",
        &r,
        &[
            "x.h h_op holder=legacy::H routes=[adl_ns(legacy::operator|, [legacy::F]), ord_ns(legacy::operator|)]",
            "x.h h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]",
        ],
    );
    assert!(stays_either(&r, "legacy::H"), "{}", r.summary());
    assert!(
        !stays_either(&r, "legacy::F") && !stays_either(&r, "legacy::operator|"),
        "F and using must move:\n{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::K"), "{}", r.summary());
}

/// `v8` (F1 §7 `hidden_friend`; kills mutant 11): `AdlFriend` is always alive -> 0 hold rows.
#[test]
fn adl_hold_v8_hidden_friend_no_row() {
    let x = "namespace legacy {\nstruct Q { friend constexpr int operator|(Q, Q) { return 0; } };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return ($(legacy::Q){} | $(legacy::Q){}) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_v8",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::Q\n",
    );
    assert_hold_golden("adl_hold_v8", &r, &[]);
    assert!(stays_either(&r, "legacy::Q") && !stays_either(&r, "legacy::K"), "{}", r.summary());
}

/// `v9` (PERINST; WP-234 F3): uninstantiated template produces 0 hold rows; `slip verify`
/// reports `changed` on the staying template pattern `legacy::never` (asserted directly here,
/// not in `relocate_render.p1`).
#[test]
fn adl_hold_v9_uninstantiated_no_row() {
    let x = "namespace ext { struct E {}; namespace ops { constexpr int operator|(E, E) { return 0; } } }\n\
             namespace legacy {\nusing ::ext::ops::operator|;\ntemplate <class T> int never(T a) { return a | a; }\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::K){}.v; }\n";
    let r = run_full_expect_verify_rejected(
        "adl_hold_v9",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::never\n",
        &[
            "finding changed 1 template <class> int legacy::never(type-parameter-0-0)",
            "observers mismatch=1",
            "verdict not_verified",
        ],
    );
    assert_hold_golden("adl_hold_v9", &r, &[]);
    assert!(
        !stays_either(&r, "legacy::operator|") && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// `v10` (UDIR): file-scope `using namespace legacy;` (`fixed` directive) + `fixed` holder
/// gives `ord_udir(legacy::operator|, fixed, fixed)` -> `operator|` stays via `S4Adl`, `K` moves.
#[test]
fn adl_hold_v10_file_scope_udir() {
    let x = "namespace ext { enum E : unsigned { ex = 1, ey = 2 }; }\n\
             namespace legacy { constexpr int operator|(ext::E, ext::E) { return 0; } struct K { int v; }; }\n";
    let m = "#include \"x.h\"\nusing namespace legacy;\nint main() { return (ext::ex | ext::ey) + $(K|legacy::K){}.v; }\n";
    let r = run_full("adl_hold_v10", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), &["m.cpp"], "");
    assert_hold_golden(
        "adl_hold_v10",
        &r,
        &["m.cpp h_op holder=fixed routes=[ord_udir(legacy::operator|(ext::E, ext::E), fixed)]"],
    );
    assert!(
        stays_either(&r, "legacy::operator|") && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// `v11` (VIA ADL-only, outside target): `combine(legacy::fx)` via `using ::ext::combine;`.
#[test]
fn adl_hold_v11_adl_only_outside_target() {
    let x = "constexpr int combine(...) { return 1; }\n\
             namespace ext { template <class T> constexpr int combine(T) { return 0; } }\n\
             namespace legacy { enum F { fx }; using ::ext::combine; struct K { int v; }; }\n";
    let m = "#include \"x.h\"\nnamespace app { int run() { return combine($(legacy::fx|~x.h:fx:legacy::fx)); } }\n\
             int main() { return app::run() + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_v11",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_v11",
        &r,
        &["m.cpp h_ent holder=none routes=[adl_ns(legacy::combine, [legacy::F])]"],
    );
    assert!(
        stays_either(&r, "legacy::combine") && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// `v12` (VIA target INSIDE root; kills mutant 8): `using d::combine;` brings `legacy::d::combine`
/// (which IS a keyed unit under `--from`), so requalifier's-row test MUST reject a shadow!
#[test]
fn adl_hold_v12_shadow_inside_root() {
    let x = "template <class T> constexpr int combine(T) { return 1; }\n\
             namespace legacy {\nnamespace d { constexpr int combine(double) { return 0; } }\n\
             using $(d|~x.h:constexpr int combine(double):legacy::d)::combine;\n\
             struct H { int v = combine(1.0); };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::H){}.v + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_v12",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::H\n",
    );
    assert_hold_golden(
        "adl_hold_v12",
        &r,
        &["x.h h_ent holder=legacy::H routes=[ord_ns(legacy::combine)]"],
    );
    assert!(
        stays_either(&r, "legacy::H")
            && stays_either(&r, "legacy::combine")
            && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// `v13` (NONCALL probe at Kiln `ad39b2f43`, which includes WP-3962 non-call function routes!):
/// `int (*p)(double) = pickf;` now carries a complete route through `using ::ext::pickf;`, so
/// `pickf` gets `h_ent` `ord_ns(legacy::pickf)` holding `using ::ext::pickf;` with `H`!
/// (`T` is a type — requalified by `$(T|=::ext::T)` per `09` R2/R4.)
#[test]
fn adl_hold_v13_noncall_probe() {
    let x = "struct T { int v = 1; }; constexpr int pickf(double) { return 1; }\n\
             namespace ext { struct T { int v = 0; }; constexpr int pickf(double) { return 0; } }\n\
             namespace legacy {\nusing ::ext::T;\nusing ::ext::pickf;\n\
             struct H { $(T|=::ext::T) t; int (*p)(double) = pickf; };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { $(legacy::H) h; return h.t.v + h.p(1.0) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_v13",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::H\n",
    );
    assert_hold_golden(
        "adl_hold_v13",
        &r,
        &["x.h h_ent holder=legacy::H routes=[ord_ns(legacy::pickf)]"],
    );
    assert!(
        stays_either(&r, "legacy::H")
            && stays_either(&r, "legacy::pickf")
            && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// `v15` (UDIR duplicate directives + Kiln WP-3961 at `ad39b2f43`): two `using namespace legacy;`
/// at global scope emit two `ord_udir` routes plus `adl_ns` on `!=` (no longer `routes=incomplete`!).
/// Under `stay legacy::S`, `operator!=` stays via `S4Adl`, while `f` moves cleanly (`nm` checked!).
#[test]
fn adl_hold_v15_dup_directive() {
    let x = "namespace legacy {\nstruct S { int v; };\nint f(int x) { return x; }\nconstexpr bool operator!=(S a, S b) { return a.v != b.v; }\n}\n";
    let m = "#include \"x.h\"\nusing namespace legacy;\nusing namespace legacy;\n\
             int g() { return $(f|legacy::f)(1) + ($(S|legacy::S){1} != $(S|legacy::S){2}); }\n\
             int main() { return g() == 2 ? 0 : 1; }\n";
    let r = run_full(
        "adl_hold_v15",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::S\n",
    );
    assert_hold_golden(
        "adl_hold_v15",
        &r,
        &[
            "m.cpp h_op holder=fixed routes=[adl_ns(legacy::operator!=(legacy::S, legacy::S), [legacy::S]), ord_udir(legacy::operator!=(legacy::S, legacy::S), fixed)]",
        ],
    );
    assert!(
        stays_either(&r, "legacy::S") && stays_either(&r, "legacy::operator!="),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::f"), "f must move:\n{}", r.summary());
    assert_nm_post("adl_hold_v15", &r, &["m.cpp"], &["acme::f(int)"]);
}

/// `kd1` (Kiln WP-3959 at `ad39b2f43`): body `begin(...)` call in `begin_impl` now carries
/// complete routes just like the trailing return type (`adl_ns(fixed, [fixed])` is always
/// alive -> 0 hold rows, everything moves cleanly!).
#[test]
fn adl_hold_kd1_body_row_routes() {
    let x = "namespace ext {\ntemplate <class T> struct A { T a[2]; constexpr T *begin() { return a; } constexpr const T *begin() const { return a; } };\n\
             template <class C> constexpr auto begin(C &c) -> decltype(c.begin()) { return c.begin(); }\n\
             template <class C> constexpr auto begin(const C &c) -> decltype(c.begin()) { return c.begin(); }\n}\n\
             namespace legacy { namespace adl_detail { using ext::begin;\n\
             template <class R> constexpr auto begin_impl(R &&r) -> decltype(begin(static_cast<R &&>(r))) { return begin(static_cast<R &&>(r)); }\n}\n\
             struct K { int v; }; }\n";
    let m = "#include \"x.h\"\nint main() { ext::A<int> v{{0, 1}}; return *$(legacy::adl_detail::begin_impl)(v) + $(legacy::K){}.v; }\n";
    let r = run_full("adl_hold_kd1", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), &["m.cpp"], "");
    assert_hold_golden("adl_hold_kd1", &r, &[]);
    assert!(!stays_either(&r, "legacy::K"), "{}", r.summary());
}

// ===================================================================================
// Part 3: F1 §7 package-4 tests (plus PR #81's `multi_ns`)
// ===================================================================================

/// F1 §7 `f1` (kills mutant 1): `stay legacy::F` keeps `using detail::operator|;` via `S4Adl`
/// while `K` moves; also proves the old wrong split image is rejected by `clang++-19` (exit 1).
#[test]
fn adl_hold_f1() {
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_f1",
        &[("x.h", F1_X), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_f1",
        &r,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]"],
    );
    assert!(
        stays_either(&r, "legacy::F") && stays_either(&r, "legacy::operator|"),
        "{}",
        r.summary()
    );
    assert!(r.reasons("legacy::operator|").contains(&StayReason::S4Adl), "{}", r.summary());
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());

    let cc = compiler();
    let bad_dir = r.fx.tree.root().join("bad_post");
    std::fs::create_dir_all(&bad_dir).unwrap();
    let bad_x = "namespace acme {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
                 using detail::operator|;\n}\nnamespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\n}\nnamespace acme {\nstruct K { int v; };\n}\n";
    let bad_m = "#include \"x.h\"\nint pick(legacy::F f) { return 0; }\nint pick(unsigned) { return 1; }\n\
                 int main() { return pick(legacy::fx | legacy::fy) + acme::K{}.v; }\n";
    std::fs::write(bad_dir.join("x.h"), bad_x).unwrap();
    std::fs::write(bad_dir.join("m.cpp"), bad_m).unwrap();
    let bin = bad_dir.join("bad.out");
    let st = std::process::Command::new(&cc)
        .args(["-std=c++20", "-I"])
        .arg(&bad_dir)
        .arg(bad_dir.join("m.cpp"))
        .arg("-o")
        .arg(&bin)
        .status()
        .expect("compile bad image");
    assert!(st.success(), "wrong split image should compile");
    let run_st = std::process::Command::new(&bin).status().expect("run bad.out");
    assert_eq!(run_st.code(), Some(1), "wrong split image must exit 1");
}

/// F1 §7 `f1_control`: under `stay legacy::K`, `F` and `using` move together; only `K` stays.
#[test]
fn adl_hold_f1_control() {
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_f1_ctrl",
        &[("x.h", F1_X), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::K\n",
    );
    assert_hold_golden(
        "adl_hold_f1_ctrl",
        &r,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]"],
    );
    assert!(
        stays_either(&r, "legacy::K")
            && !stays_either(&r, "legacy::F")
            && !stays_either(&r, "legacy::operator|"),
        "{}",
        r.summary()
    );
}

/// F1 §7 `two_enums`: `G` also uses `|`; under `stay legacy::F`, `G` stays via `S4Adl` with
/// witness while `K` moves.
#[test]
fn adl_hold_two_enums() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nenum G : unsigned { gx = 1, gy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F)) { return 0; }\nint pick($(legacy::G)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + pick($(legacy::gx|~x.h:gx =:legacy::gx) | $(legacy::gy|~x.h:gy =:legacy::gy)) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_two_enums",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_two_enums",
        &r,
        &[
            "m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]",
            "m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::G])]",
        ],
    );
    assert!(
        stays_either(&r, "legacy::G") && r.reasons("legacy::G").contains(&StayReason::S4Adl),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::K"), "{}", r.summary());
}

/// F1 §7 `named_adl_using` and `using_from_outside`.
#[test]
fn adl_hold_named_adl_and_using_from_outside() {
    let x1 = "namespace legacy {\nnamespace detail {\ntemplate <class E> int tag(E) { return 0; }\n}\n\
              using $(detail|~x.h:int tag(E):legacy::detail)::tag;\n\
              enum F : unsigned { fx = 1 };\nstruct K { int v; };\n}\n";
    let m1 = "#include \"x.h\"\nint tag(unsigned) { return 1; }\n\
              int main() { return tag($(legacy::fx|~x.h:fx =:legacy::fx)) + $(legacy::K){}.v; }\n";
    let r1 = run_full(
        "adl_hold_named_adl",
        &[("x.h", x1), ("m.cpp", m1)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_named_adl",
        &r1,
        &["m.cpp h_ent holder=none routes=[adl_ns(legacy::tag, [legacy::F])]"],
    );
    assert!(
        stays_either(&r1, "legacy::tag") && !stays_either(&r1, "legacy::K"),
        "{}",
        r1.summary()
    );

    let x2 = "namespace ext { template <class T> int describe(const T &) { return 0; } }\n\
              namespace legacy { using ::ext::describe; struct F { int v; }; struct K { int v; }; }\n";
    let m2 = "#include \"x.h\"\nint describe(...) { return 1; }\n\
              int main() { return describe($(legacy::F){}) + $(legacy::K){}.v; }\n";
    let r2 = run_full(
        "adl_hold_from_outside",
        &[("x.h", x2), ("m.cpp", m2)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_from_outside",
        &r2,
        &["m.cpp h_ent holder=none routes=[adl_ns(legacy::describe, [legacy::F])]"],
    );
    assert!(
        stays_either(&r2, "legacy::describe") && !stays_either(&r2, "legacy::K"),
        "{}",
        r2.summary()
    );
}

/// F1 §7 `using_type_no_tie` and `directive_ignored`.
#[test]
fn adl_hold_using_type_and_directive_ignored() {
    let x1 = "namespace ext { struct T { int t; }; inline int ev = 0; }\n\
              namespace legacy { using ::ext::T; using ::ext::ev; struct A { int v; }; struct K { int v; }; }\n";
    let m1 = "#include \"x.h\"\nint main() { return $(legacy::A){}.v + $(legacy::K){}.v + ext::T{}.t + ext::ev; }\n";
    let r1 = run_full(
        "adl_hold_using_type",
        &[("x.h", x1), ("m.cpp", m1)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::A\n",
    );
    assert_hold_golden("adl_hold_using_type", &r1, &[]);
    assert!(!stays_either(&r1, "legacy::K"), "{}", r1.summary());

    // `using namespace detail;` is ignored by ADL (C++ [basic.lookup.argdep]/4): 0 hold rows!
    let x2 = "namespace legacy {\nnamespace detail { struct D {}; }\nusing namespace detail;\n\
              enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m2 = "#include \"x.h\"\nint main() { return (int(unsigned($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy))) == 3 ? 0 : 1) + $(legacy::K){}.v; }\n";
    let r2 = run_full(
        "adl_hold_dir_ignored",
        &[("x.h", x2), ("m.cpp", m2)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden("adl_hold_dir_ignored", &r2, &[]);
    assert!(stays_either(&r2, "legacy::F") && !stays_either(&r2, "legacy::K"), "{}", r2.summary());
}

/// F1 §7 `directive_ordinary` (kills mutant 5): ordinary route through a using-directive
/// under `--from` (`ord_udir(legacy::a::op, pinned)`) where `a::op` is a function in `a`
/// and `H` is in `b` (`using namespace a;`). Staying `H` keeps `a::op` via `ord_udir`.
#[test]
fn adl_hold_directive_ordinary() {
    let x = "namespace ext { struct E { int v; }; }\n\
             namespace legacy {\nnamespace a { constexpr int operator+(ext::E a, ext::E b) { return a.v + b.v; } }\n\
             namespace b { using namespace a; struct H { int v = ext::E{0} + ext::E{0}; }; }\n}\n\
             namespace legacy { struct K { int v; }; }\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::b::H){}.v + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_dir_ord",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::b::H\n",
    );
    assert_hold_golden(
        "adl_hold_dir_ord",
        &r,
        &[
            "x.h h_op holder=legacy::b::H routes=[ord_udir(legacy::a::operator+(ext::E, ext::E), pinned)]",
        ],
    );
    assert!(
        stays_either(&r, "legacy::a::operator+") && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// F1 §7 `enclosing_no_bringer` and PR #81's `multi_ns` (both kill mutant 2!):
/// - `enclosing_no_bringer`: `legacy::in::X` brings `legacy::in`, NOT enclosing `legacy`!
/// - `multi_ns`: `combine(legacy::F{}, legacy::other::X{})` where `using` is in `legacy` only:
///   only `legacy::F` is in `bringers(legacy)`, NOT `legacy::other::X`!
#[test]
fn adl_hold_enclosing_no_bringer_and_multi_ns() {
    let x1 = "namespace legacy {\nstruct Enclosing { int v; };\n\
              namespace in {\nnamespace detail { template <class T> int ping(T) { return 0; } }\n\
              using $(detail|~x.h:int ping(T):legacy::in::detail)::ping;\nstruct X { int v; };\n}\n}\n";
    let m1 = "#include \"x.h\"\nint ping(...) { return 1; }\n\
              int main() { return ping($(legacy::in::X){}) + $(legacy::Enclosing){}.v; }\n";
    let r1 = run_full(
        "adl_hold_encl_no_bringer",
        &[("x.h", x1), ("m.cpp", m1)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::Enclosing\n",
    );
    assert_hold_golden(
        "adl_hold_encl_no_bringer",
        &r1,
        &["m.cpp h_ent holder=none routes=[adl_ns(legacy::in::ping, [legacy::in::X])]"],
    );
    assert!(
        stays_either(&r1, "legacy::Enclosing")
            && !stays_either(&r1, "legacy::in::X")
            && !stays_either(&r1, "legacy::in::ping"),
        "{}",
        r1.summary()
    );

    let x2 = "namespace legacy {\nnamespace detail { template <class A, class B> int combine(A, B) { return 0; } }\n\
              using $(detail|~x.h:int combine(A, B):legacy::detail)::combine;\n\
              struct F { int f; };\nnamespace other { struct X { int x; }; }\n}\n";
    let m2 = "#include \"x.h\"\nint combine(...) { return 1; }\n\
              int main() { return combine($(legacy::F){}, $(legacy::other::X){}); }\n";
    let r2 = run_full(
        "adl_hold_multi_ns",
        &[("x.h", x2), ("m.cpp", m2)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::other::X\n",
    );
    assert_hold_golden(
        "adl_hold_multi_ns",
        &r2,
        &["m.cpp h_ent holder=none routes=[adl_ns(legacy::combine, [legacy::F])]"],
    );
    assert!(
        stays_either(&r2, "legacy::other::X")
            && !stays_either(&r2, "legacy::F")
            && !stays_either(&r2, "legacy::combine"),
        "{}",
        r2.summary()
    );
}

/// F1 §7 `ttp_bringer`: template template argument `legacy::TT` IS in `AdlSet::bringers(legacy)`
/// (Kiln WP-3885) — NO refusal! Staying `legacy::TT` holds `using detail::g;` via `S4Adl`.
#[test]
fn adl_hold_ttp_bringer() {
    let x = "namespace m { template <template <class> class X> struct W {}; }\n\
             namespace detail { template <template <class> class X> int g(m::W<X>) { return 0; } }\n\
             namespace legacy {\nusing ::detail::g;\ntemplate <class> struct TT {};\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint g(...) { return 1; }\n\
             int main() { return g(m::W<$(legacy::TT)>{}) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_ttp_bringer",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::TT\n",
    );
    assert_hold_golden(
        "adl_hold_ttp_bringer",
        &r,
        &["m.cpp h_ent holder=none routes=[adl_ns(legacy::g, [legacy::TT])]"],
    );
    assert!(
        stays_either(&r, "legacy::TT")
            && stays_either(&r, "legacy::g")
            && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// F1 §7 `split_bringers` and `found_stays`:
/// - `split_bringers`: `combine(A{}, B{})` has `adl_ns(using, [A, B])`; staying `A` lets `B`
///   AND `using` move (since `B` still brings `acme`) OR staying `A` keeps `using` — check both!
/// - `found_stays`: `stay legacy::operator|` keeps bringer `F` via `S4Adl` while `K` moves!
#[test]
fn adl_hold_split_bringers_and_found_stays() {
    let x1 = "namespace legacy {\nnamespace detail { template <class X, class Y> int mix(X, Y) { return 0; } }\n\
              using $(detail|~x.h:int mix(X, Y):legacy::detail)::mix;\n\
              struct A { int v; };\nstruct B { int v; };\nstruct K { int v; };\n}\n";
    let m1 = "#include \"x.h\"\nint mix(...) { return 1; }\n\
              int main() { return mix($(legacy::A){}, $(legacy::B){}) + $(legacy::K){}.v; }\n";
    let r1 = run_full(
        "adl_hold_split_bringers",
        &[("x.h", x1), ("m.cpp", m1)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::A\n",
    );
    assert_hold_golden(
        "adl_hold_split_bringers",
        &r1,
        &["m.cpp h_ent holder=none routes=[adl_ns(legacy::mix, [legacy::A, legacy::B])]"],
    );
    // `B` moves to `acme` and `using` moves with `B`, so `mix(legacy::A{}, acme::B{})` STILL
    // finds `acme::mix` through `B`! Neither `B` nor `using` nor `K` needs to stay!
    assert!(
        stays_either(&r1, "legacy::A")
            && !stays_either(&r1, "legacy::B")
            && !stays_either(&r1, "legacy::mix")
            && !stays_either(&r1, "legacy::K"),
        "{}",
        r1.summary()
    );

    let m2 = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
              int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r2 = run_full(
        "adl_hold_found_stays",
        &[("x.h", F1_X), ("m.cpp", m2)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::operator|\n",
    );
    assert_hold_golden(
        "adl_hold_found_stays",
        &r2,
        &["m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]"],
    );
    assert!(
        stays_either(&r2, "legacy::operator|")
            && stays_either(&r2, "legacy::F")
            && !stays_either(&r2, "legacy::K"),
        "{}",
        r2.summary()
    );
}

/// F1 §7 `spec_row` (kills mutant 3): `|` instantiated inside a read-only template `dep/merge.h`.
#[test]
fn adl_hold_spec_row() {
    let ro = "#pragma once\ntemplate <class T> T merge(T a, T b) { return a | b; }\n";
    let m = "#include \"dep/merge.h\"\n#include \"x.h\"\n\
             int pick($(legacy::F)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick(merge($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy))) + $(legacy::K){}.v; }\n";
    let r = run_full(
        "adl_hold_spec_row",
        &[("dep/merge.h", ro), ("x.h", F1_X), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_spec_row",
        &r,
        &["dep/merge.h h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::F])]"],
    );
    assert!(
        stays_either(&r, "legacy::F")
            && stays_either(&r, "legacy::operator|")
            && !stays_either(&r, "legacy::K"),
        "{}",
        r.summary()
    );
}

/// F1 §7 `ordinary_only_operator` and `block_scope_off` (with `nm` checks on moved functions!).
#[test]
fn adl_hold_ordinary_only_operator_and_block_scope_off() {
    // Put `operator+` in `ext::ops` (not `ext`, which is `ext::P`'s associated namespace)
    // so ADL does NOT find it — lookup is strictly ordinary through `using ::ext::ops::operator+;`.
    let x1 = "namespace ext {\nstruct P { int v; };\nnamespace ops { constexpr int operator+(P a, P b) { return a.v + b.v; } }\n}\n\
              namespace legacy {\nusing ::ext::ops::operator+;\nint use_op() { return ext::P{0} + ext::P{0}; }\nint moved_fn() { return 0; }\n}\n";
    let m1 =
        "#include \"x.h\"\nint main() { return $(legacy::use_op)() + $(legacy::moved_fn)(); }\n";
    let r1 = run_full(
        "adl_hold_ord_only_op",
        &[("x.h", x1), ("m.cpp", m1)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::use_op\n",
    );
    assert_hold_golden(
        "adl_hold_ord_only_op",
        &r1,
        &["x.h h_op holder=legacy::use_op() routes=[ord_ns(legacy::operator+)]"],
    );
    assert!(
        stays_either(&r1, "legacy::operator+") && !stays_either(&r1, "legacy::moved_fn"),
        "{}",
        r1.summary()
    );
    assert_nm_post(
        "adl_hold_ord_only_op",
        &r1,
        &["m.cpp"],
        &["acme::moved_fn()", "legacy::use_op()"],
    );

    // `block_scope_off`: block-scope `using ::ext::operator+;` inside `f()` -> always alive (0 hold rows)!
    let x2 = "namespace ext {\nstruct P { int v; };\nconstexpr int operator+(P a, P b) { return a.v + b.v; }\n}\n\
              namespace legacy {\nint block_fn() { using ::ext::operator+; return ext::P{0} + ext::P{0}; }\n}\n";
    let m2 = "#include \"x.h\"\nint main() { return $(legacy::block_fn)(); }\n";
    let r2 = run_full(
        "adl_hold_block_off",
        &[("x.h", x2), ("m.cpp", m2)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden("adl_hold_block_off", &r2, &[]);
    assert!(!stays_either(&r2, "legacy::block_fn"), "{}", r2.summary());
    assert_nm_post("adl_hold_block_off", &r2, &["m.cpp"], &["acme::block_fn()"]);
}

/// F1 §7 `closure_bringer` and `macro_using`.
#[test]
fn adl_hold_closure_bringer_and_macro_using() {
    // `closure_bringer`: closure owned by keyed var `legacy::lam` brings `legacy` -> `adl_ns(using, [lam])`.
    let x1 = "namespace ext { template <class T> int tag(T) { return 0; } }\n\
              namespace legacy {\nusing ::ext::tag;\ninline auto lam = [] {};\nstruct K { int v; };\n}\n";
    let m1 = "#include \"x.h\"\nint tag(...) { return 1; }\n\
              int main() { return tag($(legacy::lam)) + $(legacy::K){}.v; }\n";
    let r1 = run_full(
        "adl_hold_closure_bringer",
        &[("x.h", x1), ("m.cpp", m1)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::lam\n",
    );
    assert_hold_golden(
        "adl_hold_closure_bringer",
        &r1,
        &["m.cpp h_ent holder=none routes=[adl_ns(legacy::tag, [legacy::lam])]"],
    );
    assert!(
        stays_either(&r1, "legacy::lam")
            && stays_either(&r1, "legacy::tag")
            && !stays_either(&r1, "legacy::K"),
        "{}",
        r1.summary()
    );

    // `macro_using`: LLVM `ENABLE_BITMASK_IN_NS()` shape — Round 1 `MacroBody` pins ONLY bringers,
    // never `Unrelated` or `Other`!
    let x2 = "#define ENABLE_BITMASK_IN_NS() \\\n\
                using $(::legacy::detail|~x.h:constexpr E operator|:legacy::detail)::operator|; \\\n\
                using $(::legacy::detail|~x.h:constexpr E operator&:legacy::detail)::operator&; \\\n\
                using $(::legacy::detail|~x.h:constexpr bool any:legacy::detail)::any\n\
              namespace legacy {\n\
              namespace detail {\n\
              template <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n\
              template <class E> constexpr E operator&(E a, E b) { return E(unsigned(a) & unsigned(b)); }\n\
              template <class E> constexpr bool any(E e) { return unsigned(e) != 0; }\n\
              }\n\
              ENABLE_BITMASK_IN_NS();\n\
              enum FPClassTest : unsigned { fcNan = 1, fcInf = 2 };\n\
              enum class Flags : unsigned { A = 1, B = 2 };\n\
              struct Unrelated { int u; };\n\
              struct Other { int o; };\n\
              }\n";
    let m2 = "#include \"x.h\"\n\
              int pick($(legacy::FPClassTest)) { return 0; }\nint pick(unsigned) { return 1; }\n\
              int main() {\n\
                auto t = $(legacy::fcNan|~x.h:fcNan =:legacy::fcNan) | $(legacy::fcInf|~x.h:fcInf =:legacy::fcInf);\n\
                auto f = $(legacy::Flags)::A | $(legacy::Flags)::B;\n\
                return pick(t) == 0 && any(t) && any(f) && $(legacy::Unrelated){}.u == 0 && $(legacy::Other){}.o == 0 ? 0 : 1;\n\
              }\n";
    let r2 = run_full(
        "adl_hold_macro_using",
        &[("x.h", x2), ("m.cpp", m2)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::FPClassTest\n",
    );
    assert_hold_golden(
        "adl_hold_macro_using",
        &r2,
        &[
            "m.cpp h_ent holder=none routes=[adl_ns(legacy::any, [legacy::FPClassTest])]",
            "m.cpp h_ent holder=none routes=[adl_ns(legacy::any, [legacy::Flags])]",
            "m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::FPClassTest])]",
            "m.cpp h_op holder=none routes=[adl_ns(legacy::operator|, [legacy::Flags])]",
        ],
    );
    assert!(
        stays_either(&r2, "legacy::FPClassTest") && stays_either(&r2, "legacy::Flags"),
        "{}",
        r2.summary()
    );
    // WP-252 H-F (`hf_kept_whole`, carried): the staying bringers lie in the refused
    // `macro_body` span with no run, so the root is kept whole and `Unrelated` and `Other`
    // stay with it (was: moved; `MacroBody` itself still pins only the bringers).
    assert!(hf_kept_whole(&r2, "x.h"), "{}", r2.summary());
    assert!(
        stays_either(&r2, "legacy::Unrelated") && stays_either(&r2, "legacy::Other"),
        "{}",
        r2.summary()
    );
}

// ===================================================================================
// Part 4: Ruling #2 extra permanent tests (explicit directive over-pin & implicit unnamed ns)
// ===================================================================================

/// Ruling #2 test A (also kills mutant #15 "explicit directive keyed instead of pinned"!):
/// an explicit `using namespace ::ext;` in an opening alongside a moving `struct M`, used by
/// `f()` calling `ext::h(1)`. Ruling #2 pins the directive (`d = UnitRef::Pinned` +
/// `ties.unkeyed_by_text`), which pins `M` (sound over-pin) and keeps `f()` (`S4Adl`);
/// `slip verify` accepts and `clang++-19` exits 0! Unrelated `K` in another opening still moves!
#[test]
fn adl_hold_ruling2_directive_with_moving_struct() {
    let x = "namespace ext { constexpr int h(int) { return 0; } }\n\
             constexpr int h(long) { return 1; }\n\
             namespace legacy {\nusing namespace ::ext;\nstruct M { int v; };\n}\n\
             namespace legacy {\nint f() { return h(1); }\nint moved_k() { return 0; }\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::M){}.v + $(legacy::f)() + $(legacy::moved_k)(); }\n";
    let r = run_full(
        "adl_hold_r2_udir_overpin",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden(
        "adl_hold_r2_udir_overpin",
        &r,
        &["x.h h_ent holder=legacy::f() routes=[ord_ns(pinned)]"],
    );
    assert!(
        stays_either(&r, "legacy::M") && r.reasons("legacy::M").contains(&StayReason::S6Pin),
        "{}",
        r.summary()
    );
    assert!(
        stays_either(&r, "legacy::f") && r.reasons("legacy::f").contains(&StayReason::S4Adl),
        "{}",
        r.summary()
    );
    assert!(
        !stays_either(&r, "legacy::moved_k"),
        "moved_k in separate opening must move:\n{}",
        r.summary()
    );
    assert_nm_post("adl_hold_r2_udir_overpin", &r, &["m.cpp"], &["acme::moved_k()", "legacy::f()"]);
}

/// Ruling #2 test B (implicit unnamed-namespace directive): `namespace { ... }` inside `legacy`
/// carries an implicit `UsingDirective` (`DeclFlags::IMPLICIT`). Ruling #2 filters it out
/// (`eff_udir = None` -> `ord_ns(f, h)`), so the unnamed namespace and its caller MOVE cleanly
/// to `acme` without over-pinning!
#[test]
fn adl_hold_ruling2_implicit_unnamed_ns() {
    let x = "namespace legacy {\nnamespace {\nconstexpr int secret(int x) { return x - 1; }\n}\n\
             int use_secret() { return secret(1); }\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::use_secret)(); }\n";
    let r = run_full(
        "adl_hold_r2_unnamed_ns",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    // `secret` is a requalifier's row OR `ord_ns(f, h)` with both moving cleanly: ZERO stays!
    assert!(
        r.out.stay_set.entries.is_empty(),
        "unnamed namespace must move cleanly without over-pinning:\n{}",
        r.summary()
    );
    assert_nm_post("adl_hold_r2_unnamed_ns", &r, &["m.cpp"], &["acme::use_secret()"]);
}

// ===================================================================================
// Part 5: Adversarial bug-class variants (TL, VIA, UDIR, PERINST)
// ===================================================================================

/// Adversarial **TL** variant: a function template performing BOTH range-for (`begin`/`end`/`!=`)
/// AND a class template's defaulted `operator==` (both `TokenLessSelection` via `SpecRef`!),
/// verifying staying `It` and `F` keeps only their used `using`-declarations while `moved_k` moves.
#[test]
fn adl_hold_adv_tl_template_range_for_and_defaulted_eq() {
    let x = "namespace legacy {\n\
             struct It { int *p; int operator*() const { return *p; } It &operator++() { ++p; return *this; } operator int *() const { return p; } };\n\
             struct R { int a[2]; };\n\
             enum F : unsigned { fx = 1, fy = 2 };\n\
             int moved_k() { return 0; }\n}\n\
             namespace ext {\n\
             inline $(legacy::It) begin($(legacy::R) &r) { return $(legacy::It){r.a}; }\n\
             inline $(legacy::It) end($(legacy::R) &r) { return $(legacy::It){r.a + 2}; }\n\
             inline bool operator!=($(legacy::It) a, $(legacy::It) b) { return a.p + 1 != b.p; }\n\
             constexpr bool operator==($(legacy::F), $(legacy::F)) { return true; }\n}\n\
             namespace legacy {\nusing ::ext::begin;\nusing ::ext::end;\nusing ::ext::operator!=;\nusing ::ext::operator==;\n}\n";
    let m = "#include \"x.h\"\n\
             template <class T> struct Box { T v; bool operator==(const Box &) const = default; };\n\
             template <class C> int sum_one(C &c) { int s = 0; for (int v : c) s += v; return s; }\n\
             int main() {\n\
               $(legacy::R) r{{3, 4}};\n\
               bool eq = Box<$(legacy::F)>{$(legacy::fx|~x.h:fx =:legacy::fx)} == Box<$(legacy::F)>{$(legacy::fy|~x.h:fy =:legacy::fy)};\n\
               return (sum_one(r) == 3 && eq ? 0 : 1) + $(legacy::moved_k)();\n\
             }\n";
    let r = run_full(
        "adl_hold_adv_tl",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::It\nstay legacy::R\nstay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_adv_tl",
        &r,
        &[
            "m.cpp h_imp holder=none routes=[adl_ns(legacy::begin, [legacy::R])]",
            "m.cpp h_imp holder=none routes=[adl_ns(legacy::end, [legacy::R])]",
            "m.cpp h_imp holder=none routes=[adl_ns(legacy::operator!=, [legacy::It])]",
            "m.cpp h_imp holder=none routes=[adl_ns(legacy::operator==, [legacy::F])]",
        ],
    );
    assert!(!stays_either(&r, "legacy::moved_k"), "{}", r.summary());
    assert_nm_post("adl_hold_adv_tl", &r, &["m.cpp"], &["acme::moved_k()"]);
}

/// Adversarial **VIA** variant: chained using-declaration (`legacy::inner` re-exports
/// `legacy::combine`, which itself brings `::ext::combine`) called from a macro-argument
/// expression inside editable text (`tier 1` -> `h_ent`, `ord_ns(legacy::inner::combine)`).
#[test]
fn adl_hold_adv_via_chained_using_and_macro_arg() {
    let x = "#define CALL_IT(expr) (expr)\n\
             template <class T> constexpr int combine(T) { return 1; }\n\
             namespace ext { constexpr int combine(double) { return 0; } }\n\
             namespace legacy {\nusing ::ext::combine;\nnamespace inner {\nusing $(::legacy::combine|legacy::combine);\n\
             int h() { return CALL_IT(combine(1.0)); }\n}\nint moved_k() { return 0; }\n}\n";
    let m =
        "#include \"x.h\"\nint main() { return $(legacy::inner::h)() + $(legacy::moved_k)(); }\n";
    let r = run_full(
        "adl_hold_adv_via",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::inner::h\n",
    );
    assert_hold_golden(
        "adl_hold_adv_via",
        &r,
        &["x.h h_ent holder=legacy::inner::h() routes=[ord_ns(legacy::inner::combine)]"],
    );
    assert!(
        stays_either(&r, "legacy::inner::h") && stays_either(&r, "legacy::inner::combine"),
        "{}",
        r.summary()
    );
    assert!(!stays_either(&r, "legacy::moved_k"), "{}", r.summary());
    assert_nm_post("adl_hold_adv_via", &r, &["m.cpp"], &["acme::moved_k()", "legacy::inner::h()"]);
}

/// Adversarial **UDIR** variant: a call inside `namespace legacy { using namespace ::ext; ... }`
/// that has BOTH an `adl_ns` route (through `legacy::F` + `using ::ext::tag;`) AND an ordinary
/// route through content-keyed `using namespace ::ext;`! Ruling #2's stricter-disjunction branch
/// drops the ordinary directive route rather than pinning the directive's opening, so `struct M`
/// and `moved_k()` in the SAME opening STILL MOVE cleanly!
#[test]
fn adl_hold_adv_udir_both_adl_and_directive_no_overpin() {
    // `legacy::a` holds `F` and `using ::ext::tag;`; `legacy::b` has `using namespace ::ext;`
    // (finding `ext::tag` via `ord_udir`) and `use_f()` calling `tag(a::fx)` (which ALSO has
    // `adl_ns(legacy::a::tag, [legacy::a::F])`!). Ruling #2's stricter-disjunction branch drops
    // the ordinary directive route rather than pinning `b`'s opening, so `use_f()` and `moved_k()`
    // in `b`'s opening STILL MOVE cleanly!
    let x = "namespace ext { template <class T> constexpr int tag(T) { return 0; } }\n\
             constexpr int tag(...) { return 1; }\n\
             namespace legacy {\nnamespace a {\nusing ::ext::tag;\nenum F { fx };\n}\n}\n\
             namespace legacy {\nnamespace b {\nusing namespace ::ext;\n\
             int use_f() { return tag($(a::fx|~x.h:fx:legacy::a::fx)); }\n\
             int moved_k() { return 0; }\n}\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::b::use_f)() + $(legacy::b::moved_k)(); }\n";
    let r = run_full(
        "adl_hold_adv_udir_both",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::a::F\n",
    );
    assert_hold_golden(
        "adl_hold_adv_udir_both",
        &r,
        &["x.h h_ent holder=none routes=[adl_ns(legacy::a::tag, [legacy::a::F])]"],
    );
    assert!(
        stays_either(&r, "legacy::a::F") && stays_either(&r, "legacy::a::tag"),
        "{}",
        r.summary()
    );
    assert!(
        !stays_either(&r, "legacy::b::use_f") && !stays_either(&r, "legacy::b::moved_k"),
        "must not over-pin opening when ADL route exists:\n{}",
        r.summary()
    );
    assert_nm_post(
        "adl_hold_adv_udir_both",
        &r,
        &["m.cpp"],
        &["acme::b::use_f()", "acme::b::moved_k()"],
    );
}

/// Adversarial **PERINST** variant: one function template `mix<T>` instantiated with three types:
/// `unsigned` (built-in -> no row), staying `legacy::F` (`using detail::operator|;` held), and
/// moving `legacy::G` (`operator|` in `legacy::gns` moves cleanly with `G`)! Under
/// `stay legacy::mix` + `stay legacy::F`, ONLY `F`'s `using` stays while `G` and `gns` move!
#[test]
fn adl_hold_adv_perinst_three_types_mixed() {
    let x = "namespace legacy {\n\
             namespace detail { template <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); } }\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\n\
             namespace gns {\n\
               struct G { int v; };\n\
               int operator|(G a, G b) { return a.v + b.v; }\n\
             }\n\
             template <class T> auto mix(T a, T b) { return a | b; }\n\
             int moved_k() { return 0; }\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() {\n\
               unsigned u = $(legacy::mix)(1u, 2u);\n\
               int fp = pick($(legacy::mix)($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy)));\n\
               int gp = $(legacy::mix)($(legacy::gns::G){0}, $(legacy::gns::G){0});\n\
               return (u == 3u ? 0 : 1) + fp + gp + $(legacy::moved_k)();\n\
             }\n";
    let r = run_full(
        "adl_hold_adv_perinst",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::mix\nstay legacy::F\n",
    );
    assert_hold_golden(
        "adl_hold_adv_perinst",
        &r,
        &[
            "x.h h_op holder=legacy::mix routes=[adl_ns(legacy::operator|, [legacy::F]), ord_ns(legacy::operator|)]",
            "x.h h_op holder=none routes=[adl_ns(legacy::gns::operator|(legacy::gns::G, legacy::gns::G), [legacy::gns::G])]",
        ],
    );
    assert!(
        stays_either(&r, "legacy::mix")
            && stays_either(&r, "legacy::F")
            && stays_either(&r, "legacy::operator|"),
        "{}",
        r.summary()
    );
    assert!(
        !stays_either(&r, "legacy::gns::G")
            && !stays_either(&r, "legacy::gns::operator|")
            && !stays_either(&r, "legacy::moved_k"),
        "{}",
        r.summary()
    );
    assert_nm_post(
        "adl_hold_adv_perinst",
        &r,
        &["m.cpp"],
        &["acme::gns::operator|(acme::gns::G, acme::gns::G)", "acme::moved_k()"],
    );
}

// ===================================================================================
// Part 6: WP-234 Closing Round (F1 + 4 C-linkage variants, F2, F4, promoted review probes)
// ===================================================================================

/// WP-234 F1 (`adl_hold_c_linkage_entity_in_two_view_root`; Design 195-K §4.4):
/// A dependency `dep/d.h` declares `namespace legacy { extern "C" inline int cf(int); }`
/// (unowned `c_linkage` entity: no fold entity names it, and no requalifier currently rewrites
/// calls to it). Owned `legacy::g` calls `cf(1)`.
///
/// Tested in ALL THREE shapes (overloaded global `int cf(long)` returning 2, ambiguous TU
/// using-directives `a1::cf(long)`/`a2::cf(long)`, and plain undeclared `p14`): in each case
/// `resolve_holder` treats the unowned `c_linkage` entity as `pinned`, `classify_hold` classifies
/// the row as `h_ent`, `ord_ns(pinned)` holds `legacy::g` cleanly, `legacy::K` moves, clang 19
/// pre/post both exit 0, and `slip verify` verifies.
#[test]
fn adl_hold_c_linkage_entity_in_two_view_root() {
    let dep = "#pragma once\n\
               namespace legacy { extern \"C\" inline int cf(int x) { return x - 1; } }\n";

    // 1. Overloaded variant: global C++ `int cf(long)` returns 2 (silent WA if `g` moved un-requalified).
    let m_overloaded = "#include \"dep/d.h\"\n\
                        int cf(long) { return 2; }\n\
                        namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
                        int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r_ov = run_full(
        "adl_hold_f1_c_linkage_overloaded",
        &[("dep/d.h", dep), ("m.cpp", m_overloaded)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden(
        "adl_hold_f1_c_linkage_overloaded",
        &r_ov,
        &["m.cpp h_ent holder=legacy::g() routes=[ord_ns(pinned)]"],
    );
    assert!(stays_either(&r_ov, "legacy::g"), "g must stay:\n{}", r_ov.summary());
    assert!(!stays_either(&r_ov, "legacy::K"), "K over-stays:\n{}", r_ov.summary());

    // 2. Ambiguous variant: moving `g` without requalification hits ambiguous TU lookup
    //    between `a1::cf(long)` and `a2::cf(long)`.
    let m_ambiguous = "#include \"dep/d.h\"\n\
                       namespace a1 { inline int cf(long) { return 1; } }\n\
                       namespace a2 { inline int cf(long) { return 2; } }\n\
                       using namespace a1;\n\
                       using namespace a2;\n\
                       namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
                       int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r_amb = run_full(
        "adl_hold_f1_c_linkage_ambiguous",
        &[("dep/d.h", dep), ("m.cpp", m_ambiguous)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden(
        "adl_hold_f1_c_linkage_ambiguous",
        &r_amb,
        &["m.cpp h_ent holder=legacy::g() routes=[ord_ns(pinned)]"],
    );
    assert!(stays_either(&r_amb, "legacy::g"), "g must stay:\n{}", r_amb.summary());
    assert!(!stays_either(&r_amb, "legacy::K"), "K over-stays:\n{}", r_amb.summary());

    // 3. Plain undeclared variant (review probe `p14`): no global `cf` at all.
    let m_plain = "#include \"dep/d.h\"\n\
                   namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
                   int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r_plain = run_full(
        "adl_hold_f1_c_linkage_plain",
        &[("dep/d.h", dep), ("m.cpp", m_plain)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden(
        "adl_hold_f1_c_linkage_plain",
        &r_plain,
        &["m.cpp h_ent holder=legacy::g() routes=[ord_ns(pinned)]"],
    );
    assert!(stays_either(&r_plain, "legacy::g"), "g must stay:\n{}", r_plain.summary());
    assert!(!stays_either(&r_plain, "legacy::K"), "K over-stays:\n{}", r_plain.summary());
}

/// WP-234 F1 Bug-Class Variant 1: `extern "C"` variable in `namespace legacy`.
/// - 1a (owned): owned `namespace legacy { extern "C" { inline int cv = 0; } }` moves cleanly
///   with `g` to `acme` (0 kind-7 rows, clang pre == post exit 0, `slip verify` accepts).
/// - 1b (dependency `dep/d.h` + shadowing `shadow::cv = 2`): variables carry no Kiln lookup
///   routes (Kiln C1: non-member functions only), so kind 7 emits 0 rows and `cv` has no fold
///   entity (like `v13` NONCALL / Design 195-K §4.4). Leaving `cv` unqualified after moving `g`
///   silently exits 2 and `slip verify` rejects; requalifying to `::legacy::cv` exits 0 and
///   `slip verify` accepts!
#[test]
fn adl_hold_f1_var1_extern_c_variable() {
    // 1a. Owned `extern "C"` variable inside `namespace legacy`: moves cleanly with `g`.
    let m_owned = "namespace legacy { extern \"C\" { inline int cv = 0; } }\n\
                   namespace shadow { inline int cv = 2; }\n\
                   using namespace shadow;\n\
                   namespace legacy { int g() { return cv; } struct K { int v; }; }\n\
                   int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r_owned = run_full(
        "adl_hold_f1_var1a_owned_c_var",
        &[("m.cpp", m_owned)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden("adl_hold_f1_var1a_owned_c_var", &r_owned, &[]);
    assert!(!stays_either(&r_owned, "legacy::g"), "{}", r_owned.summary());
    assert!(!stays_either(&r_owned, "legacy::K"), "{}", r_owned.summary());

    // 1b. Dependency `dep/d.h` `extern "C"` variable: 0 kind-7 routes (Kiln C1); un-requalified
    //     post exits 2 and verify rejects; requalified `::legacy::cv` exits 0 and verify accepts.
    let dep = "#pragma once\n\
               namespace legacy { extern \"C\" { inline int cv = 0; } }\n";
    let m_dep = "#include \"dep/d.h\"\n\
                 namespace shadow { inline int cv = 2; }\n\
                 using namespace shadow;\n\
                 namespace legacy { int g() { return cv; } struct K { int v; }; }\n\
                 int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let done = converge(
        "adl_hold_f1_var1b_dep_c_var",
        &[("dep/d.h", dep), ("m.cpp", m_dep)],
        &one("m.cpp"),
        "",
    );
    assert_hold_golden("adl_hold_f1_var1b_dep_c_var", &done, &[]);
    let root = done.fx.tree.root();
    let (pre_dir, bad_dir, ok_dir) =
        (root.join("zz_pre"), root.join("zz_post_bad"), root.join("zz_post_ok"));
    for (rel, pre, marks) in &done.fx.sources {
        let post_bad = render(&done, rel, pre, marks);
        let post_ok = if rel == "m.cpp" {
            post_bad.replace("return cv;", "return ::legacy::cv;")
        } else {
            post_bad.clone()
        };
        for (d, text) in
            [(&pre_dir, pre.as_str()), (&bad_dir, post_bad.as_str()), (&ok_dir, post_ok.as_str())]
        {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
    }
    let cc = compiler();
    let run_exe = |dir: &Path| -> i32 {
        let bin = dir.join("p.out");
        let o = std::process::Command::new(&cc)
            .args(["-std=c++20", "-O0", "-Wno-everything"])
            .arg(format!("-I{}", dir.display()))
            .arg(format!("-I{}/dep", dir.display()))
            .arg(dir.join("m.cpp"))
            .arg("-o")
            .arg(&bin)
            .output()
            .expect("compile var1b");
        assert!(o.status.success(), "compile failed:\n{}", String::from_utf8_lossy(&o.stderr));
        std::process::Command::new(&bin).status().expect("run var1b").code().unwrap_or(-1)
    };
    assert_eq!(run_exe(&pre_dir), 0, "pre must exit 0");
    assert_eq!(run_exe(&bad_dir), 2, "un-requalified post silently picks shadow::cv == 2");
    assert_eq!(run_exe(&ok_dir), 0, "requalified ::legacy::cv post must exit 0");
    if verify_target() {
        let kept = stayer_unit_ids(&done.out.stay_set, root, &pre_dir);
        let img_bad = verify_cli::Image {
            pre: &pre_dir,
            post: &bad_dir,
            observers: &one("m.cpp"),
            declared: "relocate legacy => :: acme\n",
            kept_keys: &kept,
            stays: &[],
            std: "c++20",
        };
        let out_bad =
            verify_cli::try_verify(&verify_cli::slip_bin(), &root.join("zz_vbad"), &img_bad)
                .expect("verify bad var1b");
        assert!(
            matches!(out_bad, verify_cli::Outcome::Rejected(_)),
            "un-requalified dep extern C var must be rejected by verify, got {out_bad:?}"
        );
        let img_ok = verify_cli::Image {
            pre: &pre_dir,
            post: &ok_dir,
            observers: &one("m.cpp"),
            declared: "relocate legacy => :: acme\n",
            kept_keys: &kept,
            stays: &[],
            std: "c++20",
        };
        let out_ok = verify_cli::try_verify(&verify_cli::slip_bin(), &root.join("zz_vok"), &img_ok)
            .expect("verify ok var1b");
        assert_eq!(
            out_ok,
            verify_cli::Outcome::Verified,
            "requalified dep extern C var must verify, got {out_ok:?}"
        );
    }
}

/// WP-234 F1 Bug-Class Variant 2: `extern "C++"` block nested inside `extern "C"`, and
/// `extern "C"` nested inside `extern "C++"`.
/// - `extern "C" { extern "C++" { inline int cppf(int); } }`: C++ linkage (NOT `c_linkage`),
///   so `cppf` IS a known fold entity in `fixed` (requalifier's row, `g` moves cleanly).
/// - `extern "C++" { extern "C" { inline int cf(int); } }`: C linkage (`c_linkage`), unowned
///   in `dep/d.h` -> `h_ent`, `ord_ns(pinned)`, `g` stays cleanly!
#[test]
fn adl_hold_f1_var2_extern_cpp_inside_extern_c() {
    // 2a. `extern "C" { extern "C++" { ... } }` -> C++ linkage -> requalifier's row.
    let dep_cpp = "#pragma once\n\
                   namespace legacy { extern \"C\" { extern \"C++\" { inline int cppf(int x) { return x - 1; } } } }\n";
    let m_cpp = "#include \"dep/d.h\"\n\
                 int cppf(long) { return 2; }\n\
                 namespace legacy { int g() { return $(cppf|legacy::cppf)(1); } struct K { int v; }; }\n\
                 int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r_cpp = run_full(
        "adl_hold_f1_var2_cpp_in_c",
        &[("dep/d.h", dep_cpp), ("m.cpp", m_cpp)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden("adl_hold_f1_var2_cpp_in_c", &r_cpp, &[]);
    assert!(
        !stays_either(&r_cpp, "legacy::g"),
        "C++ fn inside extern C must not over-stay:\n{}",
        r_cpp.summary()
    );
    assert!(!stays_either(&r_cpp, "legacy::K"), "{}", r_cpp.summary());

    // 2b. `extern "C++" { extern "C" { ... } }` -> C linkage -> held (`h_ent`, `ord_ns(pinned)`).
    let dep_c = "#pragma once\n\
                 namespace legacy { extern \"C++\" { extern \"C\" { inline int cf(int x) { return x - 1; } } } }\n";
    let m_c = "#include \"dep/d.h\"\n\
               int cf(long) { return 2; }\n\
               namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
               int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r_c = run_full(
        "adl_hold_f1_var2_c_in_cpp",
        &[("dep/d.h", dep_c), ("m.cpp", m_c)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden(
        "adl_hold_f1_var2_c_in_cpp",
        &r_c,
        &["m.cpp h_ent holder=legacy::g() routes=[ord_ns(pinned)]"],
    );
    assert!(stays_either(&r_c, "legacy::g"), "{}", r_c.summary());
    assert!(!stays_either(&r_c, "legacy::K"), "{}", r_c.summary());
}

/// WP-234 F1 Bug-Class Variant 3: a C function declared in BOTH the old root
/// (`namespace legacy { extern "C" ... }`) AND the global namespace (`extern "C" ...`),
/// tested in both declaration orders (plus `c1b`: declared in dep `legacy` and owned `legacy`).
#[test]
fn adl_hold_f1_var3_extern_c_in_root_and_global() {
    // 3a. Global `extern "C" int cf(int);` FIRST, then `dep/d.h` `namespace legacy { extern "C" inline int cf(int); }`.
    //     `keys.entity(cf)` is `::cf` (outside `from`) -> `fixed`, bold test passes on TU/global
    //     or `g` moves cleanly and still finds `::cf(int)`!
    let dep_a = "#pragma once\n\
                 extern \"C\" int cf(int x);\n\
                 namespace legacy { extern \"C\" inline int cf(int x) { return x - 1; } }\n";
    let m_a = "#include \"dep/d.h\"\n\
               int cf(long) { return 2; }\n\
               namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
               int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r_a = run_full(
        "adl_hold_f1_var3a_global_first",
        &[("dep/d.h", dep_a), ("m.cpp", m_a)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert!(!stays_either(&r_a, "legacy::K"), "{}", r_a.summary());

    // 3b. `dep/d.h` `namespace legacy { extern "C" inline int cf(int); }` FIRST, then global
    //     `extern "C" int cf(int);` declared AFTER `legacy::g`. `keys.entity(cf)` is `legacy::cf`
    //     (under `from`, unowned `c_linkage`) -> `h_ent`, `ord_ns(pinned)` -> `g` stays cleanly!
    let dep_b = "#pragma once\n\
                 namespace legacy { extern \"C\" inline int cf(int x) { return x - 1; } }\n";
    let m_b = "#include \"dep/d.h\"\n\
               int cf(long) { return 2; }\n\
               namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
               extern \"C\" int cf(int x);\n\
               int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r_b = run_full(
        "adl_hold_f1_var3b_root_first",
        &[("dep/d.h", dep_b), ("m.cpp", m_b)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden(
        "adl_hold_f1_var3b_root_first",
        &r_b,
        &["m.cpp h_ent holder=legacy::g() routes=[ord_ns(pinned)]"],
    );
    assert!(stays_either(&r_b, "legacy::g"), "{}", r_b.summary());
    assert!(!stays_either(&r_b, "legacy::K"), "{}", r_b.summary());

    // 3c. `c1b` shape: `dep/d.h` declares `namespace legacy { extern "C" int cf(int); }` AND
    //     owned `m.cpp` defines `namespace legacy { extern "C" inline int cf(int) { return 0; } }`.
    //     Because `dep/d.h` declares `cf`, `!keys.owned(cf)` -> fails closed (`h_ent`, `ord_ns(pinned)`),
    //     `g` stays cleanly, clang exits 0, `slip verify` verifies.
    let dep_c = "#pragma once\n\
                 namespace legacy { extern \"C\" int cf(int x); }\n";
    let m_c = "#include \"dep/d.h\"\n\
               namespace legacy { extern \"C\" { inline int cf(int x) { return x - 1; } } }\n\
               int cf(long) { return 2; }\n\
               namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
               int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r_c = run_full(
        "adl_hold_f1_var3c_dep_and_owned",
        &[("dep/d.h", dep_c), ("m.cpp", m_c)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden(
        "adl_hold_f1_var3c_dep_and_owned",
        &r_c,
        &["m.cpp h_ent holder=legacy::g() routes=[ord_ns(pinned)]"],
    );
    assert!(stays_either(&r_c, "legacy::g"), "{}", r_c.summary());
    assert!(!stays_either(&r_c, "legacy::K"), "{}", r_c.summary());
}

/// WP-234 F1 Bug-Class Variant 4: a `using`-declaration of a C function into `legacy`
/// (`extern "C" int cf(int); namespace legacy { using ::cf; }`), both owned and in a
/// dependency header `dep/d.h`.
#[test]
fn adl_hold_f1_var4_using_decl_of_c_function() {
    // 4a. Owned `using ::cf;` inside `namespace legacy`: `route.found` is `UsingShadow`, so
    //     `classify_hold` returns `h_ent` and `resolve_found` uses `UsingDecl` (`legacy::cf`).
    let x_owned = "extern \"C\" inline int cf(int x) { return x - 1; }\n\
                   namespace legacy {\n\
                     using ::cf;\n\
                     int g() { return cf(1); }\n\
                     struct K { int v; };\n\
                   }\n";
    let m_owned = "#include \"x.h\"\n\
                   int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    for (pn, pol) in
        [("none", ""), ("stay_using", "stay legacy::cf\n"), ("stay_g", "stay legacy::g\n")]
    {
        let r = run_full(
            &format!("adl_hold_f1_var4a_{pn}"),
            &[("x.h", x_owned), ("m.cpp", m_owned)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        assert_hold_golden(
            &format!("adl_hold_f1_var4a_{pn}"),
            &r,
            &["x.h h_ent holder=legacy::g() routes=[ord_ns(legacy::cf)]"],
        );
        assert_eq!(
            stays_either(&r, "legacy::g"),
            stays_either(&r, "legacy::cf"),
            "{}",
            r.summary()
        );
        assert!(!stays_either(&r, "legacy::K"), "{}", r.summary());
    }

    // 4b. Dependency `dep/d.h` holds `using other::cf;` inside `namespace legacy`.
    let dep_u = "#pragma once\n\
                 namespace other { extern \"C\" inline int cf(int x) { return x - 1; } }\n\
                 namespace legacy { using other::cf; }\n";
    let m_u = "#include \"dep/d.h\"\n\
               int cf(long) { return 2; }\n\
               namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
               int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r_u = run_full(
        "adl_hold_f1_var4b_dep_using",
        &[("dep/d.h", dep_u), ("m.cpp", m_u)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden(
        "adl_hold_f1_var4b_dep_using",
        &r_u,
        &["m.cpp h_ent holder=legacy::g() routes=[ord_ns(pinned)]"],
    );
    assert!(stays_either(&r_u, "legacy::g"), "g must stay with dep using-decl:\n{}", r_u.summary());
    assert!(!stays_either(&r_u, "legacy::K"), "{}", r_u.summary());
}

/// WP-234 F2 (`adl_hold_closure_bringer_text_fails_closed`): ADL through a closure type
/// held by no declaration (`Holder::Text`, a lambda owned by namespace text) fails closed
/// with `lookup_unknown:` (Design 227r §2.6 rule 6; replaces the stale WJ2 `unit_unknown`
/// clause removed from `spec/migrate.md`).
#[test]
fn adl_hold_closure_bringer_text_fails_closed() {
    let x = "namespace ext {\n\
               template <class T> constexpr int operator+(T, int) { return 0; }\n\
             }\n\
             namespace legacy {\n\
               using ::ext::operator+;\n\
               static_assert(([] {} + 1) == 0);\n\
               struct K { int v; };\n\
             }\n";
    let m = "#include \"x.h\"\nint main() { return legacy::K{}.v; }\n";
    let err =
        Fixture::try_build("adl_hold_closure_text", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"))
            .err()
            .expect("Holder::Text closure bringer must fail closed with lookup_unknown");
    assert!(
        err.starts_with("lookup_unknown:"),
        "expected lookup_unknown: for Holder::Text closure bringer, got: {err}"
    );
}

/// WP-234 F4 (`adl_hold_tu_directive_fixed_found_stays`, review probe `p10`):
/// A TU-scope `using namespace ext;` (`fixed` directive) nominating a `fixed` function
/// `ext::helper` called from `legacy::g` hits Design 227r §2.4 Row 6 (`ord_ns(fixed)` with
/// `holder=legacy::g`), so `g` over-stays today (pinned here; noted in Design 227r §5 P3/P5
/// because P3's `ord_udir` counter cannot see Row 6).
#[test]
fn adl_hold_tu_directive_fixed_found_stays() {
    let m = "namespace ext { constexpr int helper(int x) { return x - 1; } }\n\
             using namespace ext;\n\
             namespace legacy { int g() { return helper(1); } struct K { int v; }; }\n\
             int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r = run_full("adl_hold_f4_tu_dir", &[("m.cpp", m)], &one("m.cpp"), &["m.cpp"], "");
    assert_hold_golden(
        "adl_hold_f4_tu_dir",
        &r,
        &["m.cpp h_ent holder=legacy::g() routes=[ord_ns(fixed)]"],
    );
    assert!(stays_either(&r, "legacy::g"), "F4 pins Row-6 over-stay of g:\n{}", r.summary());
    assert!(!stays_either(&r, "legacy::K"), "K must move:\n{}", r.summary());
}

/// Promoted review probes `p1` (ADL through template argument), `p7`/`p7b` (ADL through
/// function-pointer / overload-set argument), and `p2` (hidden friend through template arg).
#[test]
fn adl_hold_rv_p1_p2_p7_adl_bringer_shapes() {
    // p1: ADL through a template argument `ext::Box<legacy::Tag>` with global fallback.
    let p1_x = "#pragma once\n\
                namespace ext { template <class T> struct Box { int t; }; }\n\
                inline int f(...) { return 9; }\n\
                namespace legacy {\n\
                struct Tag { int v; };\n\
                inline int f(ext::Box<$(Tag|legacy::Tag)>) { return 0; }\n\
                struct K { int v; };\n\
                }\n";
    let p1_m = "#include \"x.h\"\n\
                int main() { return f(ext::Box<$(legacy::Tag)>{}) + $(legacy::K){}.v; }\n";
    for (pn, pol) in
        [("none", ""), ("stay_f", "stay legacy::f\n"), ("stay_tag", "stay legacy::Tag\n")]
    {
        let r = run_full(
            &format!("adl_hold_rv_p1_{pn}"),
            &[("x.h", p1_x), ("m.cpp", p1_m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        assert_eq!(stays_either(&r, "legacy::Tag"), pn != "none", "{}", r.summary());
        assert!(!stays_either(&r, "legacy::K"), "{}", r.summary());
    }

    // p2: hidden friend found only by ADL through a template argument.
    let p2_x = "#pragma once\n\
                namespace ext { template <class T> struct Box { int t; }; }\n\
                inline int hf(...) { return 9; }\n\
                namespace legacy {\n\
                struct H { friend int hf(ext::Box<H>) { return 0; } };\n\
                inline int use() { return hf(ext::Box<$(H|legacy::H)>{}); }\n\
                struct K { int v; };\n\
                }\n";
    let p2_m = "#include \"x.h\"\n\
                int main() { return hf(ext::Box<$(legacy::H)>{}) + $(legacy::use)() + $(legacy::K){}.v; }\n";
    for (pn, pol) in
        [("none", ""), ("stay_h", "stay legacy::H\n"), ("stay_use", "stay legacy::use\n")]
    {
        let r = run_full(
            &format!("adl_hold_rv_p2_{pn}"),
            &[("x.h", p2_x), ("m.cpp", p2_m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        assert_hold_golden(&format!("adl_hold_rv_p2_{pn}"), &r, &[]);
        assert!(!stays_either(&r, "legacy::K"), "{}", r.summary());
    }

    // p7 + p7b: ADL through a function-pointer argument and overload-set name argument.
    let p7_x = "#pragma once\n\
                namespace legacy {\n\
                struct T { int v; };\n\
                inline int cb($(T|legacy::T)) { return 0; }\n\
                inline int apply(int (*)($(T|legacy::T))) { return 0; }\n\
                struct K { int v; };\n\
                }\n\
                inline int apply(...) { return 9; }\n";
    let p7_m = "#include \"x.h\"\n\
                int main() { return apply(&$(legacy::cb)) + apply($(legacy::cb)) + $(legacy::K){}.v; }\n";
    let overload_only_m = "#include \"x.h\"\n\
                           int main() { return apply($(legacy::cb)) + $(legacy::K){}.v; }\n";
    for (sub, m) in [("p7", p7_m), ("p7b", overload_only_m)] {
        for (pn, pol) in
            [("none", ""), ("stay_apply", "stay legacy::apply\n"), ("stay_t", "stay legacy::T\n")]
        {
            let r = run_full(
                &format!("adl_hold_rv_{sub}_{pn}"),
                &[("x.h", p7_x), ("m.cpp", m)],
                &one("m.cpp"),
                &["m.cpp"],
                pol,
            );
            assert!(!stays_either(&r, "legacy::K"), "{}", r.summary());
        }
    }
}

/// Promoted review probes `p3` (operator using-decl staying & outer non-prefix root),
/// `p4` (two-view named call), `p5` (two-view ordinary operator), and `p6` (two-view arrival
/// rejected by `slip verify`).
#[test]
fn adl_hold_rv_p3_p4_p5_p6_two_view_and_using() {
    // p3: operator via using-decl under `legacy`, and in `outer` under `outer::legacy => acme`.
    let p3_x = "#pragma once\n\
                namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr E operator|(E, E) { return E(0); } } }\n\
                namespace legacy {\n\
                using ::ext::ops::operator|;\n\
                struct S { unsigned v = unsigned(ext::ex | ext::ey); };\n\
                struct K { int v; };\n\
                }\n";
    let p3_m = "#include \"x.h\"\n\
                int main() { return int($(legacy::S){}.v) + $(legacy::K){}.v; }\n";
    for (pn, pol) in
        [("none", ""), ("stay_using", "stay legacy::operator|\n"), ("stay_s", "stay legacy::S\n")]
    {
        let r = run_full(
            &format!("adl_hold_rv_p3_{pn}"),
            &[("x.h", p3_x), ("m.cpp", p3_m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        assert_eq!(
            stays_either(&r, "legacy::S"),
            stays_either(&r, "legacy::operator|"),
            "{}",
            r.summary()
        );
        assert!(!stays_either(&r, "legacy::K"), "{}", r.summary());
    }
    let p3_outer_x = "#pragma once\n\
                      namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr E operator|(E, E) { return E(0); } } }\n\
                      namespace outer { using ::ext::ops::operator|; }\n\
                      namespace outer::legacy { struct S { unsigned v = unsigned(ext::ex | ext::ey); }; struct K { int v; }; }\n";
    let p3_outer_m = "#include \"x.h\"\n\
                      int main() { return int($(outer::legacy::S){}.v) + $(outer::legacy::K){}.v; }\n";
    let r_outer = run_full_rule(
        "adl_hold_rv_p3_outer",
        "outer::legacy",
        "acme",
        &[("x.h", p3_outer_x), ("m.cpp", p3_outer_m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert!(stays_either(&r_outer, "outer::legacy::S"), "{}", r_outer.summary());
    assert!(!stays_either(&r_outer, "outer::legacy::K"), "{}", r_outer.summary());

    // p4: two-view named call (requalifier's row -> `g` does not over-stay).
    let p4_dep = "#pragma once\nnamespace legacy { inline int f(int) { return 1; } }\n";
    let p4_x = "#pragma once\n\
                inline int f(long) { return 2; }\n\
                #include \"dep/old.h\"\n\
                namespace legacy { inline int g() { return $(f|legacy::f)(1); } struct K { int v; }; }\n";
    let p4_m = "#include \"x.h\"\n\
                int main() { return $(legacy::g)() == 1 ? $(legacy::K){}.v : 1; }\n";
    let r_p4 = run_full(
        "adl_hold_rv_p4",
        &[("dep/old.h", p4_dep), ("x.h", p4_x), ("m.cpp", p4_m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert!(!stays_either(&r_p4, "legacy::g"), "g over-stays:\n{}", r_p4.summary());
    assert!(!stays_either(&r_p4, "legacy::K"), "{}", r_p4.summary());

    // p5: two-view ordinary operator -> `g` stays (`h_op`), `K` moves.
    let p5_dep = "#pragma once\n\
                  namespace ext { enum E { a = 1 }; }\n\
                  namespace legacy { constexpr int operator+(ext::E, int) { return 7; } }\n";
    let p5_x = "#pragma once\n\
                #include \"dep/old.h\"\n\
                namespace legacy { inline int g() { return ext::a + 1; } struct K { int v; }; }\n";
    let p5_m = "#include \"x.h\"\n\
                int main() { return $(legacy::g)() == 7 ? $(legacy::K){}.v : 1; }\n";
    let r_p5 = run_full(
        "adl_hold_rv_p5",
        &[("dep/old.h", p5_dep), ("x.h", p5_x), ("m.cpp", p5_m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert!(stays_either(&r_p5, "legacy::g"), "{}", r_p5.summary());
    assert!(!stays_either(&r_p5, "legacy::K"), "{}", r_p5.summary());

    // p6: two-view arrival (Design 227r §0.4 P4 open): post image picks arriving `acme::operator|`
    //     (exits non-zero instead of 0) and `slip verify` rejects the wrong image!
    let p6_dep = "#pragma once\n\
                  namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr E operator|(E, E) { return E(0); } } }\n\
                  namespace acme { using ::ext::ops::operator|; }\n";
    let p6_x = "#pragma once\n\
                #include \"dep/acme.h\"\n\
                namespace legacy { struct S { unsigned v = unsigned(ext::ex | ext::ey) - 3u; }; }\n";
    let p6_m = "#include \"x.h\"\n\
                int main() { return int($(legacy::S){}.v); }\n";
    let done_p6 = converge(
        "adl_hold_rv_p6",
        &[("dep/acme.h", p6_dep), ("x.h", p6_x), ("m.cpp", p6_m)],
        &one("m.cpp"),
        "",
    );
    let root = done_p6.fx.tree.root();
    let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
    for (rel, pre, marks) in &done_p6.fx.sources {
        let post = render(&done_p6, rel, pre, marks);
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
    }
    if verify_target() {
        let kept = stayer_unit_ids(&done_p6.out.stay_set, root, &pre_dir);
        let img = verify_cli::Image {
            pre: &pre_dir,
            post: &post_dir,
            observers: &one("m.cpp"),
            declared: "relocate legacy => :: acme\n",
            kept_keys: &kept,
            stays: &[],
            std: "c++20",
        };
        let outcome =
            verify_cli::try_verify(&verify_cli::slip_bin(), &root.join("zz_verify"), &img)
                .expect("try_verify p6");
        assert!(
            matches!(outcome, verify_cli::Outcome::Rejected(_)),
            "p6 arrival wrong image must be rejected by verify, got {outcome:?}"
        );
    }
}

/// Promoted review probes `p8` (file-scope unnamed-ns helper), `p9` (file-scope `extern "C"`
/// helper), `p11` (libc `strlen`), and `p13` (owned `extern "C"` inside `legacy`): zero over-stays.
#[test]
fn adl_hold_rv_p8_p9_p11_p13_no_overstay() {
    // p8: file-scope unnamed-namespace helper.
    let p8_m = "namespace { int helper(int x) { return x - 1; } }\n\
                namespace legacy { int g() { return helper(1); } struct K { int v; }; }\n\
                int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r8 = run_full("adl_hold_rv_p8", &[("m.cpp", p8_m)], &one("m.cpp"), &["m.cpp"], "");
    assert_hold_golden("adl_hold_rv_p8", &r8, &[]);
    assert!(!stays_either(&r8, "legacy::g"), "g over-stays:\n{}", r8.summary());

    // p9: file-scope `extern "C"` block.
    let p9_m = "extern \"C\" { int c_helper(int x) { return x - 1; } }\n\
                namespace legacy { int g() { return c_helper(1); } struct K { int v; }; }\n\
                int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r9 = run_full("adl_hold_rv_p9", &[("m.cpp", p9_m)], &one("m.cpp"), &["m.cpp"], "");
    assert_hold_golden("adl_hold_rv_p9", &r9, &[]);
    assert!(!stays_either(&r9, "legacy::g"), "g over-stays:\n{}", r9.summary());

    // p11: libc `strlen`.
    let p11_m = "#include <string.h>\n\
                 namespace legacy { int g() { return int(strlen(\"a\")) - 1; } struct K { int v; }; }\n\
                 int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r11 = run_full("adl_hold_rv_p11", &[("m.cpp", p11_m)], &one("m.cpp"), &["m.cpp"], "");
    assert_hold_golden("adl_hold_rv_p11", &r11, &[]);
    assert!(!stays_either(&r11, "legacy::g"), "g over-stays:\n{}", r11.summary());

    // p13: owned `extern "C"` inside `namespace legacy` — moves cleanly with `g`.
    let p13_m = "namespace legacy { extern \"C\" int cf(int x) { return x - 1; } }\n\
                 namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
                 int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";
    let r13 = run_full("adl_hold_rv_p13", &[("m.cpp", p13_m)], &one("m.cpp"), &["m.cpp"], "");
    assert_hold_golden("adl_hold_rv_p13", &r13, &[]);
    assert!(!stays_either(&r13, "legacy::g"), "g over-stays:\n{}", r13.summary());
}

/// WP-269 SF (review-260 repro + boundary variants): a dependent qualified call
/// `legacy::f(t)` (with overloaded `f(int)` / `f(long)` so the pattern row has
/// `entity == None`, `how == RefLookup::None`, and `qualifier != NONE`) carries a Kiln
/// WP-4142 `RouteKind::Qualified` route and MUST be skipped by `row.qualified` at the top
/// of `holds.rs::process_row` (not reach the fail-closed `Qualified` arm). Narrowing the
/// outer skip to `row.how == RefLookup::Qualified` (mutant M1) fails this test with
/// `lookup_unknown:`.
///
/// Variant probes covered:
/// - `uninst`: exact review repro (uninstantiated `g(T t)` calling `legacy::f(t)`);
/// - `inst_global`: instantiated `g(T t)` calling both `legacy::f(t)` and `::legacy::f(t)`;
/// - `nondep`: non-dependent qualified call `legacy::f(0)` (`how == RefLookup::Qualified`);
/// - `global_new`: global-qualified `::new`, `::delete`, `::operator new`, `::operator delete`;
/// - `qual_adl`: qualified `::legacy::f(s)` / `legacy::f(s)` alongside unqualified ADL `f(s)`.
#[test]
fn wp269_qualified_dependent_call_and_variants() {
    // 1. Exact review-260 repro (uninstantiated template pattern with dependent `legacy::f(t)`).
    let uninst_x = "#pragma once\n\
                    namespace legacy {\n\
                    int f(int);\n\
                    int f(long);\n\
                    template <class T> int g(T t) { return $(legacy::f|legacy::f(int))(t); }\n\
                    }\n";
    let uninst_m = "#include \"x.h\"\nint main() { return 0; }\n";
    let r_uninst = run_full(
        "wp269_qual_dep_uninst",
        &[("x.h", uninst_x), ("m.cpp", uninst_m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden("wp269_qual_dep_uninst", &r_uninst, &[]);
    assert!(!stays_either(&r_uninst, "legacy::g"), "g over-stays:\n{}", r_uninst.summary());

    // 2. Instantiated dependent qualified + global-qualified calls (`legacy::f(t)` + `::legacy::f(t)`).
    let inst_x = "#pragma once\n\
                  namespace legacy {\n\
                  inline int f(int) { return 1; }\n\
                  inline int f(long) { return 2; }\n\
                  template <class T> int g(T t) {\n\
                      return $(legacy::f|legacy::f(int))(t) + $(::legacy::f|legacy::f(int))(t);\n\
                  }\n\
                  }\n";
    let inst_m = "#include \"x.h\"\n\
                  int main() { return ($(legacy::g)(0) + $(legacy::g)(0L) == 6) ? 0 : 1; }\n";
    let r_inst = run_full(
        "wp269_qual_dep_inst",
        &[("x.h", inst_x), ("m.cpp", inst_m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden("wp269_qual_dep_inst", &r_inst, &[]);
    assert!(!stays_either(&r_inst, "legacy::g"), "g over-stays:\n{}", r_inst.summary());

    // 3. Non-dependent qualified call (`how == RefLookup::Qualified`).
    let nondep_x = "#pragma once\n\
                    namespace legacy {\n\
                    inline int f(int) { return 1; }\n\
                    inline int f(long) { return 2; }\n\
                    inline int h() { return $(legacy::f|legacy::f(int))(0) + $(legacy::f|legacy::f(long))(0L); }\n\
                    }\n";
    let nondep_m = "#include \"x.h\"\n\
                    int main() { return $(legacy::h)() == 3 ? 0 : 1; }\n";
    let r_nondep = run_full(
        "wp269_qual_nondep",
        &[("x.h", nondep_x), ("m.cpp", nondep_m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden("wp269_qual_nondep", &r_nondep, &[]);
    assert!(!stays_either(&r_nondep, "legacy::h"), "h over-stays:\n{}", r_nondep.summary());

    // 4. Global-qualified `::new`, `::delete`, `::operator new`, `::operator delete`.
    let new_x = "#pragma once\n\
                 namespace legacy {\n\
                 struct S { int v = 4; };\n\
                 inline int h() {\n\
                     S *p = ::new S;\n\
                     int *q = static_cast<int *>(::operator new(sizeof(int)));\n\
                     *q = p->v;\n\
                     int r = *q;\n\
                     ::operator delete(q);\n\
                     ::delete p;\n\
                     return r;\n\
                 }\n\
                 }\n";
    let new_m = "#include \"x.h\"\n\
                 int main() { return $(legacy::h)() == 4 ? 0 : 1; }\n";
    let r_new = run_full(
        "wp269_qual_global_new",
        &[("x.h", new_x), ("m.cpp", new_m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden("wp269_qual_global_new", &r_new, &[]);
    assert!(!stays_either(&r_new, "legacy::h"), "h over-stays:\n{}", r_new.summary());

    // 5. Qualified calls (`::legacy::f(s)`, `legacy::f(s)`) alongside unqualified ADL `f(s)`.
    let adl_x = "#pragma once\n\
                 namespace legacy {\n\
                 struct S {};\n\
                 inline int f(S) { return 1; }\n\
                 inline int u() {\n\
                     S s;\n\
                     return $(::legacy::f|legacy::f)(s) + $(legacy::f|legacy::f)(s) + $(f|legacy::f)(s);\n\
                 }\n\
                 }\n";
    let adl_m = "#include \"x.h\"\n\
                 int main() { return $(legacy::u)() == 3 ? 0 : 1; }\n";
    let r_adl = run_full(
        "wp269_qual_and_adl",
        &[("x.h", adl_x), ("m.cpp", adl_m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert_hold_golden("wp269_qual_and_adl", &r_adl, &[]);
    assert!(!stays_either(&r_adl, "legacy::u"), "u over-stays:\n{}", r_adl.summary());
}
