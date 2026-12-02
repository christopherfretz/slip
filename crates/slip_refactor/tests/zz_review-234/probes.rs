//! Review 234 probes (independent reviewer; not for merge).
//!
//! Each probe converges, renders with the reference rewriter, compiles, links and runs
//! the pre and post images with clang 19, runs `slip verify` (under `slip_cli`'s
//! `relocate_render_verify`), and prints the kind-7 hold rows and the stay set. The
//! assertions state what a correct plan must give.

use super::*;

use slip_model::migrate::HoldClass;

fn zfmt_uref(by_key: &BTreeMap<Digest, String>, u: UnitRef) -> String {
    match u {
        UnitRef::Fixed => "fixed".to_owned(),
        UnitRef::Pinned => "pinned".to_owned(),
        UnitRef::Keyed(k) => {
            by_key.get(&k).cloned().unwrap_or_else(|| format!("key:{}", &k.to_string()[..8]))
        }
    }
}

fn zgolden(done: &Done) -> Vec<String> {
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
                let c = match class {
                    HoldClass::HOp => "h_op",
                    HoldClass::HImp => "h_imp",
                    HoldClass::HRo => "h_ro",
                    HoldClass::HEnt => "h_ent",
                    HoldClass::HDep => "h_dep",
                    HoldClass::HNamed => "h_named",
                };
                let h = holder.map_or_else(|| "none".to_owned(), |u| zfmt_uref(&by_key, u));
                let mut rs: Vec<String> = routes
                    .iter()
                    .map(|r| {
                        let f = zfmt_uref(&by_key, r.found);
                        match &r.kind {
                            HoldRouteKind::AdlNs { bringers } => {
                                let bs: Vec<String> =
                                    bringers.iter().map(|&b| zfmt_uref(&by_key, b)).collect();
                                format!("adl_ns({f}, [{}])", bs.join(", "))
                            }
                            HoldRouteKind::OrdNs => format!("ord_ns({f})"),
                            HoldRouteKind::OrdUdir { directive } => {
                                format!("ord_udir({f}, {})", zfmt_uref(&by_key, *directive))
                            }
                        }
                    })
                    .collect();
                rs.sort();
                out.push(format!("{rel} {c} holder={h} routes=[{}]", rs.join(", ")));
            }
        }
    }
    out.sort();
    out
}

struct Probe {
    done: Done,
    pre_exit: Option<i32>,
    post_exit: Option<i32>,
    post_diag: String,
    verify: String,
}

fn exe(cc: &Path, dir: &Path, mains: &[&str]) -> (Option<i32>, String) {
    let o = std::process::Command::new(cc)
        .args(["-std=c++20", "-O0", "-Wno-everything"])
        .arg(format!("-I{}", dir.display()))
        .arg(format!("-I{}/dep", dir.display()))
        .args(mains.iter().map(|m| dir.join(m)))
        .arg("-o")
        .arg(dir.join("p.out"))
        .output()
        .expect("clang");
    if !o.status.success() {
        return (None, String::from_utf8_lossy(&o.stderr).into_owned());
    }
    let st = std::process::Command::new(dir.join("p.out")).status().expect("run");
    (st.code(), String::new())
}

fn probe_rule(
    tag: &str,
    rule: &MigrateRule,
    files: &[(&str, &str)],
    mains: &[&str],
    policy: &str,
) -> Probe {
    let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
    let fx = Fixture::build_rule(tag, rule, files, &obs);
    let done = converge_fx(tag, fx, policy);
    let root = done.fx.tree.root().to_path_buf();
    let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
    for (rel, pre, marks) in &done.fx.sources {
        let post = render(&done, rel, pre, marks);
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
    }
    let cc = compiler();
    let (pre_exit, pre_diag) = exe(&cc, &pre_dir, mains);
    assert_eq!(pre_exit, Some(0), "{tag}: pre image must exit 0:\n{pre_diag}");
    let (post_exit, post_diag) = exe(&cc, &post_dir, mains);
    let mut verify = "not run (relocate_render target)".to_owned();
    if verify_target() {
        let kept = stayer_unit_ids(&done.out.stay_set, &root, &pre_dir);
        let stays = policy_stays(policy);
        let declared = if rule.to.len() == 1 {
            format!("relocate {} => :: {}\n", ns_str(&rule.from), ns_str(&rule.to))
        } else {
            let to_parent = ns_str(&rule.to[..rule.to.len() - 1]);
            let to_leaf = String::from_utf8_lossy(rule.to.last().unwrap());
            format!("relocate {} => {to_parent} :: {to_leaf}\n", ns_str(&rule.from))
        };
        let img = verify_cli::Image {
            pre: &pre_dir,
            post: &post_dir,
            observers: &obs,
            declared: &declared,
            kept_keys: &kept,
            stays: &stays,
            std: "c++20",
        };
        verify = match verify_cli::try_verify(&verify_cli::slip_bin(), &root.join("zz_verify"), &img)
        {
            Ok(verify_cli::Outcome::Verified) => "verified".to_owned(),
            Ok(verify_cli::Outcome::Rejected(r)) => format!("rejected {:?}", r.lines),
            Ok(verify_cli::Outcome::Failed(m)) => format!("failed {m}"),
            Err(e) => format!("error {e}"),
        };
    }
    eprintln!(
        "PROBE {tag} policy={policy:?}\n  holds={:#?}\n  pre_exit={pre_exit:?} post_exit={post_exit:?}\n  post_diag={post_diag}\n  verify={verify}\n  summary:\n{}",
        zgolden(&done),
        done.summary()
    );
    Probe { done, pre_exit, post_exit, post_diag, verify }
}

fn probe(tag: &str, files: &[(&str, &str)], mains: &[&str], policy: &str) -> Probe {
    probe_rule(tag, &rule(), files, mains, policy)
}

/// A correct plan: the post image links and exits as the pre image, and verify accepts.
fn assert_correct(p: &Probe) {
    assert_eq!(p.post_exit, p.pre_exit, "post differs:\n{}\n{}", p.post_diag, p.done.summary());
    if verify_target() {
        assert_eq!(p.verify, "verified", "{}", p.done.summary());
    }
}

// Q3 (1): ADL through a template argument of a moving class, with a global fallback.
const P1_X: &str = "#pragma once\n\
    namespace ext { template <class T> struct Box { int t; }; }\n\
    inline int f(...) { return 9; }\n\
    namespace legacy {\n\
    struct Tag { int v; };\n\
    inline int f(ext::Box<$(Tag|legacy::Tag)>) { return 0; }\n\
    struct K { int v; };\n\
    }\n";
const P1_M: &str = "#include \"x.h\"\n\
    int main() { return f(ext::Box<$(legacy::Tag)>{}) + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p1_adl_template_arg() {
    for (pn, pol) in [("none", ""), ("stay_f", "stay legacy::f\n"), ("stay_tag", "stay legacy::Tag\n")]
    {
        let p = probe(&format!("zz_rv234_p1_{pn}"), &[("x.h", P1_X), ("m.cpp", P1_M)], &["m.cpp"], pol);
        assert_correct(&p);
        assert_eq!(stays_either(&p.done, "legacy::Tag"), pn != "none", "{}", p.done.summary());
        assert!(!stays_either(&p.done, "legacy::K"), "{}", p.done.summary());
    }
}

// Q3 (1b): ADL through a function-pointer argument (the parameter type brings the namespace).
const P7_X: &str = "#pragma once\n\
    namespace legacy {\n\
    struct T { int v; };\n\
    inline int cb($(T|legacy::T)) { return 0; }\n\
    inline int apply(int (*)($(T|legacy::T))) { return 0; }\n\
    struct K { int v; };\n\
    }\n\
    inline int apply(...) { return 9; }\n";
const P7_M: &str = "#include \"x.h\"\n\
    int main() { return apply(&$(legacy::cb)) + apply($(legacy::cb)) + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p7_adl_function_pointer() {
    for (pn, pol) in [
        ("none", ""),
        ("stay_apply", "stay legacy::apply\n"),
        ("stay_t", "stay legacy::T\n"),
    ] {
        let p = probe(&format!("zz_rv234_p7_{pn}"), &[("x.h", P7_X), ("m.cpp", P7_M)], &["m.cpp"], pol);
        assert_correct(&p);
        assert!(!stays_either(&p.done, "legacy::K"), "{}", p.done.summary());
    }
}

// Q3 (2): a hidden friend found only by ADL, through a template argument.
const P2_X: &str = "#pragma once\n\
    namespace ext { template <class T> struct Box { int t; }; }\n\
    inline int hf(...) { return 9; }\n\
    namespace legacy {\n\
    struct H { friend int hf(ext::Box<H>) { return 0; } };\n\
    inline int use() { return hf(ext::Box<$(H|legacy::H)>{}); }\n\
    struct K { int v; };\n\
    }\n";
const P2_M: &str = "#include \"x.h\"\n\
    int main() { return hf(ext::Box<$(legacy::H)>{}) + $(legacy::use)() + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p2_hidden_friend() {
    for (pn, pol) in [("none", ""), ("stay_h", "stay legacy::H\n"), ("stay_use", "stay legacy::use\n")]
    {
        let p = probe(&format!("zz_rv234_p2_{pn}"), &[("x.h", P2_X), ("m.cpp", P2_M)], &["m.cpp"], pol);
        assert_correct(&p);
        assert!(!stays_either(&p.done, "legacy::K"), "{}", p.done.summary());
    }
}

// Q3 (3): an operator found through a using-declaration that stays (policy), and one in an
// enclosing namespace outside the root (`outer::legacy => acme`: not a prefix of `to`).
const P3_X: &str = "#pragma once\n\
    namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr E operator|(E, E) { return E(0); } } }\n\
    namespace legacy {\n\
    using ::ext::ops::operator|;\n\
    struct S { unsigned v = unsigned(ext::ex | ext::ey); };\n\
    struct K { int v; };\n\
    }\n";
const P3_M: &str = "#include \"x.h\"\n\
    int main() { return int($(legacy::S){}.v) + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p3_operator_using_staying() {
    for (pn, pol) in [
        ("none", ""),
        ("stay_using", "stay legacy::operator|\n"),
        ("stay_s", "stay legacy::S\n"),
    ] {
        let p = probe(&format!("zz_rv234_p3_{pn}"), &[("x.h", P3_X), ("m.cpp", P3_M)], &["m.cpp"], pol);
        assert_correct(&p);
        assert_eq!(
            stays_either(&p.done, "legacy::S"),
            stays_either(&p.done, "legacy::operator|"),
            "{}",
            p.done.summary()
        );
        assert!(!stays_either(&p.done, "legacy::K"), "{}", p.done.summary());
    }
    // The using-declaration in `outer` (outside the root), rule `outer::legacy => acme`.
    let x = "#pragma once\n\
        namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr E operator|(E, E) { return E(0); } } }\n\
        namespace outer { using ::ext::ops::operator|; }\n\
        namespace outer::legacy { struct S { unsigned v = unsigned(ext::ex | ext::ey); }; struct K { int v; }; }\n";
    let m = "#include \"x.h\"\n\
        int main() { return int($(outer::legacy::S){}.v) + $(outer::legacy::K){}.v; }\n";
    let r = MigrateRule::parse("outer::legacy", "acme").unwrap();
    let p = probe_rule("zz_rv234_p3_outer", &r, &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "");
    assert_correct(&p);
    assert!(stays_either(&p.done, "outer::legacy::S"), "{}", p.done.summary());
}

// Q3 (4a): two views. A dependency keeps old-root `legacy::f`; owned code in `legacy`
// calls it unqualified. Requalification (`::legacy::f`) keeps it: the caller can move.
const P4_DEP: &str = "#pragma once\nnamespace legacy { inline int f(int) { return 1; } }\n";
const P4_X: &str = "#pragma once\n\
    inline int f(long) { return 2; }\n\
    #include \"dep/old.h\"\n\
    namespace legacy { inline int g() { return $(f|legacy::f)(1); } struct K { int v; }; }\n";
const P4_M: &str = "#include \"x.h\"\n\
    int main() { return $(legacy::g)() == 1 ? $(legacy::K){}.v : 1; }\n";

#[test]
fn zz_rv234_p4_two_view_named_call() {
    let p = probe(
        "zz_rv234_p4",
        &[("dep/old.h", P4_DEP), ("x.h", P4_X), ("m.cpp", P4_M)],
        &["m.cpp"],
        "",
    );
    assert_correct(&p);
    assert!(!stays_either(&p.done, "legacy::K"), "{}", p.done.summary());
    // Over-stay check: requalification keeps the call, so `g` need not stay.
    assert!(!stays_either(&p.done, "legacy::g"), "g over-stays:\n{}", p.done.summary());
}

// Q3 (4b): two views. A dependency keeps an old-root operator found by ordinary lookup
// only: the caller must stay (no requalification keeps an operator).
const P5_DEP: &str = "#pragma once\n\
    namespace ext { enum E { a = 1 }; }\n\
    namespace legacy { constexpr int operator+(ext::E, int) { return 7; } }\n";
const P5_X: &str = "#pragma once\n\
    #include \"dep/old.h\"\n\
    namespace legacy { inline int g() { return ext::a + 1; } struct K { int v; }; }\n";
const P5_M: &str = "#include \"x.h\"\n\
    int main() { return $(legacy::g)() == 7 ? $(legacy::K){}.v : 1; }\n";

#[test]
fn zz_rv234_p5_two_view_operator_ordinary() {
    let p = probe(
        "zz_rv234_p5",
        &[("dep/old.h", P5_DEP), ("x.h", P5_X), ("m.cpp", P5_M)],
        &["m.cpp"],
        "",
    );
    assert_correct(&p);
    assert!(stays_either(&p.done, "legacy::g"), "{}", p.done.summary());
    assert!(!stays_either(&p.done, "legacy::K"), "{}", p.done.summary());
}

// Q3 (4c): two views, arrival. A dependency's `acme` already holds a using-declaration of
// an operator; the moved code finds it (an arrival, design 227r §0.4: P4). Verify must
// reject the image the fold converges on, whatever the fold does.
const P6_DEP: &str = "#pragma once\n\
    namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr E operator|(E, E) { return E(0); } } }\n\
    namespace acme { using ::ext::ops::operator|; }\n";
const P6_X: &str = "#pragma once\n\
    #include \"dep/acme.h\"\n\
    namespace legacy { struct S { unsigned v = unsigned(ext::ex | ext::ey) - 3u; }; }\n";
const P6_M: &str = "#include \"x.h\"\n\
    int main() { return int($(legacy::S){}.v); }\n";

#[test]
fn zz_rv234_p6_two_view_arrival() {
    let p = probe(
        "zz_rv234_p6",
        &[("dep/acme.h", P6_DEP), ("x.h", P6_X), ("m.cpp", P6_M)],
        &["m.cpp"],
        "",
    );
    if p.post_exit != p.pre_exit && verify_target() {
        assert_ne!(p.verify, "verified", "V: a wrong image verified:\n{}", p.done.summary());
    }
}

// Over-stay: a file-scope unnamed-namespace helper called from the root.
const P8_M: &str = "namespace { int helper(int x) { return x - 1; } }\n\
    namespace legacy { int g() { return helper(1); } struct K { int v; }; }\n\
    int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p8_anon_helper_overstay() {
    let p = probe("zz_rv234_p8", &[("m.cpp", P8_M)], &["m.cpp"], "");
    assert_correct(&p);
    assert!(!stays_either(&p.done, "legacy::g"), "g over-stays:\n{}", p.done.summary());
}

// Q3 (1c): ADL through an overload-set name argument only.
const P7B_M: &str = "#include \"x.h\"\n\
    int main() { return apply($(legacy::cb)) + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p7b_adl_overload_set_name() {
    for (pn, pol) in [("none", ""), ("stay_apply", "stay legacy::apply\n"), ("stay_t", "stay legacy::T\n")] {
        let p = probe(&format!("zz_rv234_p7b_{pn}"), &[("x.h", P7_X), ("m.cpp", P7B_M)], &["m.cpp"], pol);
        assert_correct(&p);
        assert!(!stays_either(&p.done, "legacy::K"), "{}", p.done.summary());
    }
}

// Over-stay: a C function declared in an `extern "C"` block at file scope, called from the root.
const P9_M: &str = "extern \"C\" { int c_helper(int x) { return x - 1; } }\n\
    namespace legacy { int g() { return c_helper(1); } struct K { int v; }; }\n\
    int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p9_extern_c_overstay() {
    let p = probe("zz_rv234_p9", &[("m.cpp", P9_M)], &["m.cpp"], "");
    assert_correct(&p);
    assert!(!stays_either(&p.done, "legacy::g"), "g over-stays:\n{}", p.done.summary());
}

// Over-stay: a file-scope `using namespace ext;` (outside the root) and a fixed function it
// nominates, called from the root. The directive is at the translation unit, which encloses
// `acme`: the moved caller still finds it.
const P10_M: &str = "namespace ext { constexpr int helper(int x) { return x - 1; } }\n\
    using namespace ext;\n\
    namespace legacy { int g() { return helper(1); } struct K { int v; }; }\n\
    int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p10_file_scope_directive_overstay() {
    let p = probe("zz_rv234_p10", &[("m.cpp", P10_M)], &["m.cpp"], "");
    assert_correct(&p);
    assert!(!stays_either(&p.done, "legacy::g"), "g over-stays:\n{}", p.done.summary());
}

// Over-stay: libc's `strlen` (glibc `extern "C"` block) called unqualified from the root.
const P11_M: &str = "#include <string.h>\n\
    namespace legacy { int g() { return int(strlen(\"a\")) - 1; } struct K { int v; }; }\n\
    int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p11_libc_overstay() {
    let p = probe("zz_rv234_p11", &[("m.cpp", P11_M)], &["m.cpp"], "");
    assert_correct(&p);
    assert!(!stays_either(&p.done, "legacy::g"), "g over-stays:\n{}", p.done.summary());
}

// Over-stay: `using namespace std;` at file scope and an unqualified `std::abs(int)`.
const P12_M: &str = "#include <cstdlib>\n\
    using namespace std;\n\
    namespace legacy { int g() { return abs(-1) - 1; } struct K { int v; }; }\n\
    int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p12_using_namespace_std_overstay() {
    let p = probe("zz_rv234_p12", &[("m.cpp", P12_M)], &["m.cpp"], "");
    assert_correct(&p);
    assert!(!stays_either(&p.done, "legacy::g"), "g over-stays:\n{}", p.done.summary());
}

// MR2 reachability (bold test also passing for a namespace under `from`): an `extern "C"`
// function declared inside the root, called unqualified from the root. If the unit model
// made `cf` `fixed`, MR2 would let `g` move away from it.
const P13_M: &str = "namespace legacy { extern \"C\" int cf(int x) { return x - 1; } }\n\
    namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
    int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p13_extern_c_in_root() {
    let p = probe("zz_rv234_p13", &[("m.cpp", P13_M)], &["m.cpp"], "");
    assert_correct(&p);
}

// MR2 reachability / open MF: the same with the C function in a dependency header (two-view
// root). The extract classifies `cf(1)` as a requalifier's row (the C-linkage entity is
// keyed), so no hold is written and `g` moves; the fold has no entity for `cf` (the harness
// cannot mark it), so nothing here shows the requalifier writing `legacy::cf`. This probe
// FAILS by design (harness image leaves `cf(1)`: clang 19 "use of undeclared identifier").
const P14_D: &str = "#pragma once\nnamespace legacy { extern \"C\" inline int cf(int x) { return x - 1; } }\n";
const P14_M: &str = "#include \"dep/d.h\"\n\
    namespace legacy { int g() { return cf(1); } struct K { int v; }; }\n\
    int main() { return $(legacy::g)() + $(legacy::K){}.v; }\n";

#[test]
fn zz_rv234_p14_extern_c_in_dep_root() {
    let p = probe("zz_rv234_p14", &[("dep/d.h", P14_D), ("m.cpp", P14_M)], &["m.cpp"], "");
    assert_correct(&p);
}
