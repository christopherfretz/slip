//! Review-254 probes (independent reviewer, WP-254 / 195-Ka A3, OWN-G). Mounted as a child
//! module of `relocate_render.rs`, so `slip_cli`'s `relocate_render_verify` runs them with
//! `slip verify` (this file runs its own `slip parse/declare/verify` with `--rebuilt`).

use super::*;

/// `owned = [root]`, `readonly = [root/dep]`, `rebuilt = [root/gen]` (+ `extra_rebuilt`).
fn zz_fixture(
    name: &str,
    files: &[(&str, &str)],
    observers: &[(&str, &[&str])],
    extra_rebuilt: &[&str],
    setup: &dyn Fn(&Path),
) -> Result<Fixture, String> {
    zz_fixture_owned(name, files, observers, extra_rebuilt, &[""], setup)
}

/// [`zz_fixture`] with `owned = [root/<rel>...]` (`""` is the root itself).
fn zz_fixture_owned(
    name: &str,
    files: &[(&str, &str)],
    observers: &[(&str, &[&str])],
    extra_rebuilt: &[&str],
    owned_rel: &[&str],
    setup: &dyn Fn(&Path),
) -> Result<Fixture, String> {
    let sources: Vec<(String, String, Vec<Mark>)> = files
        .iter()
        .map(|&(rel, src)| {
            let (pre, marks) = strip_marks(src);
            (rel.to_owned(), pre, marks)
        })
        .collect();
    let owned_files: Vec<(&str, &[u8])> =
        sources.iter().map(|(p, s, _)| (p.as_str(), s.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), name, &owned_files).expect("create tree");
    setup(tree.root());
    let root_str = tree.root().to_string_lossy().into_owned();
    let mut rebuilt = vec![format!("{root_str}/gen").into_bytes()];
    rebuilt.extend(extra_rebuilt.iter().map(|r| format!("{root_str}/{r}").into_bytes()));
    rebuilt.sort();
    let ownership = Ownership {
        owned: owned_rel
            .iter()
            .map(|r| if r.is_empty() { root_str.clone() } else { format!("{root_str}/{r}") })
            .map(String::into_bytes)
            .collect(),
        readonly: vec![format!("{root_str}/dep").into_bytes()],
        rebuilt,
    };
    let mut files_map = BTreeMap::new();
    for (rel, src, _) in &sources {
        files_map.insert(format!("{root_str}/{rel}").into_bytes(), src.as_bytes().to_vec());
    }
    let mut store = Store::default();
    let mut items = Vec::new();
    let mut extracted = Vec::new();
    for &(main, extra_args) in observers {
        let obs = tree.observer(main, "c++20", extra_args);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let r = rule();
        let own = ownership.clone();
        let obs_c = obs.clone();
        let (mut shard, obs_res) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                slip_kiln::parse_observer_with(&obs_c, slip_model::Phase::Map, 1, opts, |unit| {
                    let subject_path = |f: FileId| -> Vec<u8> {
                        unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                    };
                    extract_facts(unit, &r, &own, &subject_path)
                })
            })
            .expect("spawn thread")
            .join()
            .expect("join thread")
            .expect("parse observer");
        let facts = obs_res.expect("unit produced")?;
        shard.facts = Some(publish_facts(&facts, &mut store).expect("publish_facts"));
        items.push((obs.id, shard.to_bytes()));
        extracted.push(facts);
    }
    Ok(Fixture {
        tree,
        store,
        shards: BuiltShards { items },
        files_map,
        extracted,
        sources,
        ownership,
        rule: rule(),
    })
}

fn zz_fold(fx: &Fixture, derived: Derived) -> Result<FoldOutput, FoldError> {
    let mut opts = FoldOptions::new(fx.rule.clone(), fx.ownership.clone(), Wraps::Wired, derived);
    fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts)
}

/// `plan_unit` (the map, with H-M on rebuilt roots) for one observer under `out`.
fn zz_plan(fx: &Fixture, main: &str, args: &[&str], out: &FoldOutput) -> Result<(), String> {
    let obs = fx.tree.observer(main, "c++20", args);
    let own = fx.ownership.clone();
    let r = fx.rule.clone();
    let basis = out.basis.clone();
    let parts = out.parts_bytes.clone();
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let sites = slip_kiln::sites::Sites::new(unit, &own);
                let fref = |f: FileId| sites.file_ref(f);
                slip_refactor::relocate::plan_unit(
                    unit,
                    &r,
                    &own,
                    slip_model::hash::content_digest(b"zz-254"),
                    &basis,
                    &parts,
                    &fref,
                    &sp,
                )
                .map(|_| ())
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .map_err(|e| format!("parse: {e}"))?
        .1
        .expect("unit callback")
}

fn zz_run(bin: &Path, dir: &Path, args: &[&str]) -> (i32, String, String) {
    let o = std::process::Command::new(bin).current_dir(dir).args(args).output().unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// Renders the converged image, asks clang 19 for pre and post, and (in the verify
/// target) runs `slip parse/declare/verify` with `--owned <pre> --readonly <pre>/dep
/// --rebuilt <pre>/gen`, the planner's kept keys as `stayer` lines. Returns the verdict
/// (`"n/a"` outside the verify target) and the post texts.
fn zz_images(tag: &str, done: &Done, obs: &[(&str, &[&str])]) -> (String, String) {
    let dep = done.fx.tree.root().join("dep").is_dir();
    let mut lists: Vec<(&str, &str)> = vec![("--owned", ""), ("--rebuilt", "gen")];
    if dep {
        lists.push(("--readonly", "dep"));
    }
    zz_images_with(tag, done, obs, &lists)
}

/// [`zz_images`] with the verify run's lists given as `(flag, path relative to the pre
/// tree)`; `""` is the pre tree itself.
fn zz_images_with(
    tag: &str,
    done: &Done,
    obs: &[(&str, &[&str])],
    lists_rel: &[(&str, &str)],
) -> (String, String) {
    let root = done.fx.tree.root();
    let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
    let mut posts = Vec::new();
    for (rel, pre, marks) in &done.fx.sources {
        let post = render(done, rel, pre, marks);
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
        posts.push(format!("--- {rel}\n{post}"));
    }
    let posts = posts.join("\n");
    let cc = compiler();
    for &(main, args) in obs {
        let (ok, diag) = clang(&cc, &pre_dir, main, args);
        assert!(ok, "{tag}: pre of {main} does not compile:\n{diag}");
        let (ok, diag) = clang(&cc, &post_dir, main, args);
        assert!(ok, "{tag}: post of {main} does not compile:\n{diag}\n{posts}\n{}", done.summary());
    }
    if !verify_target() {
        return ("n/a".to_owned(), posts);
    }
    let work = root.join("zz_v254");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    let pre_s = pre_dir.to_string_lossy().into_owned();
    let post_s = post_dir.to_string_lossy().into_owned();
    let entries: Vec<String> = obs
        .iter()
        .map(|(main, words)| {
            let mut cmd = "clang++ -std=c++20 -I. -Idep".to_owned();
            for w in *words {
                cmd.push(' ');
                cmd.push_str(w);
            }
            format!(
                "{{\"directory\": \"{pre_s}\", \"file\": \"{main}\", \"command\": \"{cmd} -c {main}\"}}"
            )
        })
        .collect();
    std::fs::write(work.join("cdb.json"), format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    let bin = verify_cli::slip_bin();
    let list_paths: Vec<(String, String)> = lists_rel
        .iter()
        .map(|&(f, r)| {
            (f.to_owned(), if r.is_empty() { pre_s.clone() } else { format!("{pre_s}/{r}") })
        })
        .collect();
    let mut lists: Vec<&str> = Vec::new();
    for (f, p) in &list_paths {
        lists.push(f.as_str());
        lists.push(p.as_str());
    }
    let mut a = vec!["parse", "--db", "cdb.json", "--store", "store", "-j", "1"];
    a.extend(lists.iter().copied());
    let (c, o, e) = zz_run(&bin, &work, &a);
    assert_eq!(c, 0, "{tag}: slip parse: {o}\n{e}");
    let plan = o.lines().find_map(|l| l.strip_prefix("plan ")).expect("plan").to_owned();
    let kept = stayer_unit_ids(&done.out.stay_set, root, &pre_dir);
    let mut decl = String::from("relocate legacy => :: acme\n");
    for k in &kept {
        let _ = writeln!(decl, "stayer @{k}");
    }
    decl.push_str("enumerate\n");
    std::fs::write(work.join("declared.txt"), &decl).unwrap();
    let mut a = vec!["declare", "--plan", &plan, "--store", "store", "--from", "declared.txt"];
    a.extend(["--out", "d.decl"]);
    a.extend(lists.iter().copied());
    a.extend(["--root", pre_s.as_str(), "--post", post_s.as_str()]);
    let (c, o, e) = zz_run(&bin, &work, &a);
    if c != 0 {
        return (format!("declare failed {c}: {}", e.trim()), posts);
    }
    let _ = o;
    let a = vec![
        "verify",
        "--plan",
        &plan,
        "--store",
        "store",
        "--round",
        "1",
        "--declared",
        "d.decl",
        "--root",
        pre_s.as_str(),
        "--post",
        post_s.as_str(),
        "--report",
        "rep.json",
    ];
    let (c, o, e) = zz_run(&bin, &work, &a);
    let rep = std::fs::read_to_string(work.join("rep.json")).unwrap_or_default();
    let v = slip_model::json::parse(rep.as_bytes()).ok();
    let verdict = v
        .as_ref()
        .and_then(|v| v.get("verdict"))
        .and_then(slip_model::json::Value::as_str)
        .unwrap_or("?")
        .to_owned();
    eprintln!("{tag}: verify exit {c} verdict {verdict}\n{o}\n{e}");
    (verdict, posts)
}

fn zz_reasons(done: &Done, name: &str) -> Vec<StayReason> {
    done.reasons(name)
}

fn zz_assert_verified(tag: &str, verdict: &str, posts: &str, done: &Done) {
    if verify_target() {
        assert_eq!(verdict, "verified", "{tag}: verify\n{posts}\n{}", done.summary());
    }
}

// ---------------------------------------------------------------------------
// Q2 (a): dual-declared entity, owned opening + rebuilt root opening, both orders.

#[test]
fn zz_review_254_dual_declared_both_orders_mixed_owned_block() {
    for (tag, first, second) in [
        ("zz254_dual_gen_first", "gen/gen.h", "own.h"),
        ("zz254_dual_own_first", "own.h", "gen/gen.h"),
    ] {
        let a = format!(
            "#include \"{first}\"\n#include \"{second}\"\n\
             namespace legacy {{ int dual() {{ return 1; }} int mover() {{ return 2; }} }}\n\
             int main() {{ return $(legacy::dual|legacy::dual)() + $(legacy::mover|legacy::mover)(); }}\n"
        );
        let files: [(&str, &str); 3] = [
            ("gen/gen.h", "#pragma once\nnamespace legacy { int dual(); }\n"),
            ("own.h", "#pragma once\nnamespace legacy { int dual(); int mover(); }\n"),
            ("a.cpp", &a),
        ];
        let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
        let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
        let done = converge_fx(tag, fx, "");
        assert_eq!(zz_reasons(&done, "legacy::dual"), vec![StayReason::S1gGenerated], "{tag}");
        assert!(!done.stays("legacy::mover"), "{tag}: mover must move\n{}", done.summary());
        for &(m, a) in &obs {
            zz_plan(&done.fx, m, a, &done.out).unwrap_or_else(|e| panic!("{tag}: plan: {e}"));
        }
        let (verdict, posts) = zz_images(tag, &done, &obs);
        eprintln!("{tag}:\n{posts}");
        zz_assert_verified(tag, &verdict, &posts, &done);
    }
}

// ---------------------------------------------------------------------------
// Q2 (b): rebuilt fragments included inside owned blocks, nested two deep.

#[test]
fn zz_review_254_rebuilt_fragments_nested_two_deep_move() {
    let tag = "zz254_frag_nested";
    let files: [(&str, &str); 5] = [
        ("gen/outer.inc", "#include \"gen/inner.inc\"\ninline int outer_f() { return inner_f(); }\n"),
        ("gen/inner.inc", "inline int inner_f() { return 3; }\n"),
        ("gen/sub.inc", "inline int sub_f() { return 4; }\n"),
        ("gen/ns.inc", "namespace deep {\n#include \"gen/sub.inc\"\n}\n"),
        (
            "a.cpp",
            "namespace legacy {\n#include \"gen/outer.inc\"\n}\n\
             namespace legacy { namespace inner {\n#include \"gen/ns.inc\"\n} }\n\
             int main() { return $(legacy::outer_f|legacy::outer_f)() + \
             $(legacy::inner::deep::sub_f|legacy::inner::deep::sub_f)(); }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let done = converge_fx(tag, fx, "");
    for n in ["legacy::outer_f", "legacy::inner_f", "legacy::inner::deep::sub_f"] {
        assert!(!done.stays(n), "{tag}: {n} must move\n{}", done.summary());
    }
    assert_eq!(
        done.out.counters.iter().find(|c| c.name == "m4.fold.generated_held").map(|c| c.value),
        Some(0)
    );
    zz_plan(&done.fx, "a.cpp", &[], &done.out).unwrap();
    let (verdict, posts) = zz_images(tag, &done, &obs);
    eprintln!("{tag}:\n{posts}");
    zz_assert_verified(tag, &verdict, &posts, &done);
}

// ---------------------------------------------------------------------------
// Q2 (c): rebuilt root opening reached only by `#include MACRO` or only by `-include`.

#[test]
fn zz_review_254_rebuilt_root_via_macro_include_and_dash_include() {
    let tag = "zz254_macro_inc";
    let files: [(&str, &str); 3] = [
        ("gen/viamacro.h", "#pragma once\nnamespace legacy { int vm(); }\n"),
        ("gen/forced.h", "#pragma once\nnamespace legacy { int fi(); }\n"),
        (
            "a.cpp",
            "#define GEN_HDR \"gen/viamacro.h\"\n#include GEN_HDR\n\
             namespace legacy { int vm() { return 1; } int fi() { return 2; } int mv() { return 3; } }\n\
             int main() { return $(legacy::vm|legacy::vm)() + $(legacy::fi|legacy::fi)() + \
             $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let args: &[&str] = &["-include", "gen/forced.h"];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", args)];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let done = converge_fx(tag, fx, "");
    assert_eq!(zz_reasons(&done, "legacy::vm"), vec![StayReason::S1gGenerated], "{tag}");
    assert_eq!(zz_reasons(&done, "legacy::fi"), vec![StayReason::S1gGenerated], "{tag}");
    assert!(!done.stays("legacy::mv"), "{tag}\n{}", done.summary());
    zz_plan(&done.fx, "a.cpp", args, &done.out).unwrap();
    let (verdict, posts) = zz_images(tag, &done, &obs);
    eprintln!("{tag}:\n{posts}");
    zz_assert_verified(tag, &verdict, &posts, &done);
}

// ---------------------------------------------------------------------------
// Q2 (d): a reference in a rebuilt file that needs respelling (class X, `rebuilt`).

#[test]
fn zz_review_254_rebuilt_reference_to_mover() {
    let tag = "zz254_rebuilt_ref";
    let files: [(&str, &str); 3] = [
        ("api.h", "#pragma once\nnamespace legacy { inline int target() { return 1; } }\n"),
        ("gen/req.inc", "inline int call_target() { return legacy::target(); }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/req.inc\"\n\
             int main() { return call_target() + $(legacy::target|legacy::target)(); }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let done = converge_fx(tag, fx, "");
    eprintln!(
        "{tag}: target stays={} rounds={:?}\n{}",
        done.stays("legacy::target"),
        done.rounds,
        done.summary()
    );
    let plan = zz_plan(&done.fx, "a.cpp", &[], &done.out);
    eprintln!("{tag}: plan {plan:?}");
    // Record the image outcome (clang on the post decides; the reference rewriter, like
    // Slip, never edits a rebuilt file).
    let root = done.fx.tree.root();
    let post_dir = root.join("zz_post_ref");
    for (rel, pre, marks) in &done.fx.sources {
        let post = render(&done, rel, pre, marks);
        std::fs::create_dir_all(post_dir.join(rel).parent().unwrap()).unwrap();
        std::fs::write(post_dir.join(rel), post).unwrap();
    }
    let (ok, diag) = clang(&compiler(), &post_dir, "a.cpp", &[]);
    eprintln!("{tag}: post compiles={ok}\n{diag}");
    assert!(ok || done.stays("legacy::target"), "{tag}: stale rebuilt reference\n{diag}");
}

// ---------------------------------------------------------------------------
// Q2 (e): Wired vs Unwired on one input.

#[test]
fn zz_review_254_wired_vs_unwired() {
    let tag = "zz254_wired";
    let files: [(&str, &str); 2] = [
        ("gen/abi.h", "#pragma once\nnamespace legacy { extern int G; int gf(); }\n"),
        (
            "a.cpp",
            "#include \"gen/abi.h\"\nnamespace legacy { int G = 0; int gf() { return G; } int m() { return 1; } }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let un = zz_fold(&fx, Derived::Unwired).unwrap();
    let wi = zz_fold(&fx, Derived::Wired).unwrap();
    let names = fx.names();
    let show = |o: &FoldOutput| {
        o.stay_set
            .entries
            .iter()
            .map(|e| {
                let n = names.iter().find(|(_, k)| **k == e.key).map_or("?", |(n, _)| n.as_str());
                format!("{n}:{:?}", e.reasons)
            })
            .collect::<Vec<_>>()
    };
    eprintln!("{tag}: unwired {:?} kept {}", show(&un), un.stay_set.kept.len());
    eprintln!("{tag}: wired   {:?} kept {}", show(&wi), wi.stay_set.kept.len());
    let held = |o: &FoldOutput| {
        o.counters.iter().find(|c| c.name == "m4.fold.generated_held").map(|c| c.value)
    };
    assert_eq!(held(&un), Some(2));
    assert_eq!(held(&wi), Some(0));
    zz_plan(&fx, "a.cpp", &[], &un).unwrap();
    let e = zz_plan(&fx, "a.cpp", &[], &wi).unwrap_err();
    eprintln!("{tag}: wired plan: {e}");
    assert!(e.contains("h_violation"), "{e}");
}

// ---------------------------------------------------------------------------
// Q2 (f): S1g and S1 on one unit (two observers).

#[test]
fn zz_review_254_s1g_and_s1_one_unit() {
    let tag = "zz254_s1g_s1";
    let files: [(&str, &str); 4] = [
        ("gen/gen.h", "#pragma once\nnamespace legacy { int both(); }\n"),
        ("dep/dep.h", "#pragma once\nnamespace legacy { int both(); }\n"),
        ("a.cpp", "#include \"gen/gen.h\"\nint fa() { return $(legacy::both|legacy::both)(); }\n"),
        (
            "b.cpp",
            "#include \"gen/gen.h\"\n#include \"dep/dep.h\"\n\
             int fb() { return $(legacy::both|legacy::both)(); }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let done = converge_fx(tag, fx, "");
    let r = zz_reasons(&done, "legacy::both");
    eprintln!("{tag}: reasons {r:?} kept {:?}\n{}", done.out.stay_set.kept, done.summary());
    assert!(r.contains(&StayReason::S1Dependency) && r.contains(&StayReason::S1gGenerated));
    for &(m, a) in &obs {
        zz_plan(&done.fx, m, a, &done.out).unwrap();
    }
    let (verdict, posts) = zz_images(tag, &done, &obs);
    zz_assert_verified(tag, &verdict, &posts, &done);
}

// ---------------------------------------------------------------------------
// The ownership scan and H-M walk agree on every construct of a rebuilt root opening.

#[test]
fn zz_review_254_rebuilt_root_kitchen_sink() {
    let tag = "zz254_sink";
    let files: [(&str, &str); 3] = [
        ("dep/other.h", "#pragma once\nnamespace other { inline int o() { return 0; } }\n"),
        (
            "gen/sink.h",
            "#pragma once\n#include \"dep/other.h\"\n\
             namespace legacy {\n\
             int kf();\n\
             struct KS { int m(); friend int kfriend(KS) { return 0; } };\n\
             template <class T> struct KT;\n\
             template <class T> int ktf(T) { return 0; }\n\
             template <class T> constexpr int kv = 1;\n\
             template <class T> concept KC = true;\n\
             enum class KE { a };\n\
             typedef int KTd;\n\
             using KU = int;\n\
             namespace kalias = ::other;\n\
             using ::other::o;\n\
             using namespace ::other;\n\
             inline namespace kin { inline int kinf() { return 0; } }\n\
             namespace { inline int kanon() { return 0; } }\n\
             extern \"C++\" { int kcpp(); }\n\
             static_assert(sizeof(int) > 0);\n\
             template <> int ktf<char>(char);\n\
             template <class T> KT(T) -> KT<T>;\n\
             }\n",
        ),
        (
            "a.cpp",
            "#include \"gen/sink.h\"\n\
             namespace legacy { int kf() { return 1; } template <class T> struct KT { KT(T) {} T t; };\n\
             int KS::m() { return 2; } int kcpp() { return 3; } template <> int ktf<char>(char) { return 4; }\n\
             int mv() { return 5; } }\n\
             int main() { return $(legacy::kf|legacy::kf)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let done = converge_fx(tag, fx, "");
    eprintln!("{tag}:\n{}", done.summary());
    assert!(!done.stays("legacy::mv"));
    zz_plan(&done.fx, "a.cpp", &[], &done.out).unwrap_or_else(|e| panic!("{tag}: plan: {e}"));
    let (verdict, posts) = zz_images(tag, &done, &obs);
    zz_assert_verified(tag, &verdict, &posts, &done);
}

// ---------------------------------------------------------------------------
// A qualified file-scope definition in a rebuilt file (no `--from` opening around it):
// the `!saw_from_opening` arm of `in_rebuilt_from_opening`.

#[test]
fn zz_review_254_rebuilt_qualified_definition_at_tu_scope() {
    let tag = "zz254_qualdef";
    let files: [(&str, &str); 3] = [
        ("api.h", "#pragma once\nnamespace legacy { int q(); int other(); }\n"),
        ("gen/q.inc", "int legacy::q() { return 1; }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/q.inc\"\n\
             namespace legacy { int other() { return 2; } }\n\
             int main() { return $(legacy::q|legacy::q)() + $(legacy::other|legacy::other)(); }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let done = converge_fx(tag, fx, "");
    eprintln!("{tag}:\n{}", done.summary());
    assert_eq!(zz_reasons(&done, "legacy::q"), vec![StayReason::S1gGenerated], "{tag}");
    zz_plan(&done.fx, "a.cpp", &[], &done.out).unwrap();
    let (verdict, posts) = zz_images(tag, &done, &obs);
    zz_assert_verified(tag, &verdict, &posts, &done);
}

// ---------------------------------------------------------------------------
// Q3: OWN-G2 evasions (the fold's `UnlistedDeclaringFiles`).

fn zz_unlisted(fx: &Fixture) -> Vec<String> {
    let root = format!("{}/", fx.tree.root().to_string_lossy());
    match zz_fold(fx, Derived::Unwired) {
        Ok(_) => Vec::new(),
        Err(FoldError::UnlistedDeclaringFiles { files }) => files
            .iter()
            .map(|f| String::from_utf8_lossy(f).trim_start_matches(&root).to_owned())
            .collect(),
        Err(e) => vec![format!("other error: {e}")],
    }
}

#[test]
fn zz_review_254_unlisted_through_symlink_and_dotdot_is_listed() {
    let tag = "zz254_symlink";
    let files: [(&str, &str); 3] = [
        ("gen/x.h", "#pragma once\nnamespace legacy { int x(); }\n"),
        ("gen/y.h", "#pragma once\nnamespace legacy { int y(); }\n"),
        (
            "a.cpp",
            "#include \"link/x.h\"\n#include \"sub/../gen/y.h\"\n\
             namespace legacy { int x() { return 1; } int y() { return 2; } }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|root| {
        std::os::unix::fs::symlink(root.join("gen"), root.join("link")).unwrap();
        std::fs::create_dir_all(root.join("sub")).unwrap();
    })
    .unwrap();
    assert_eq!(zz_unlisted(&fx), Vec::<String>::new());
    let out = zz_fold(&fx, Derived::Unwired).unwrap();
    let held = out.counters.iter().find(|c| c.name == "m4.fold.generated_held").unwrap().value;
    assert_eq!(held, 2, "symlinked and `..` rebuilt headers are rebuilt");
}

#[test]
fn zz_review_254_unlisted_symlink_into_listed_tree_from_outside() {
    // An unlisted directory outside the tree, reached through a symlink inside `gen/`:
    // its real path is in no list, so it is unlisted.
    let tag = "zz254_symlink_out";
    let files: [(&str, &str); 2] = [
        ("gen/keep.h", "#pragma once\n"),
        ("a.cpp", "#include \"gen/ext/z.h\"\nint f() { return legacy::z(); }\n"),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let outside = common::work_root().join(format!("zz254-outside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("z.h"), "#pragma once\nnamespace legacy { int z(); }\n").unwrap();
    let o2 = outside.clone();
    let fx = zz_fixture(tag, &files, &obs, &[], &move |root| {
        std::os::unix::fs::symlink(&o2, root.join("gen/ext")).unwrap();
    })
    .unwrap();
    let u = zz_unlisted(&fx);
    eprintln!("{tag}: {u:?}");
    assert_eq!(u.len(), 1, "{u:?}");
    assert!(u[0].ends_with("/z.h"), "{u:?}");
}

#[test]
fn zz_review_254_unlisted_macro_made_declarations() {
    // (1) A macro defined in an unlisted header, expanded in an owned file: the declaration
    //     is written in the owned file (no error). (2) A macro defined in an owned header,
    //     expanded in an unlisted header: the unlisted header declares (error).
    let tag = "zz254_macro_decl";
    let files: [(&str, &str); 4] = [
        ("ext/mac.h", "#pragma once\n#define DECLARE_IT namespace legacy { int by_macro(); }\n"),
        ("src/own_mac.h", "#pragma once\n#define DECL2 namespace legacy { int m2(); }\n"),
        ("ext/use.h", "#pragma once\n#include \"src/own_mac.h\"\nDECL2\n"),
        (
            "src/a.cpp",
            "#include \"ext/mac.h\"\nDECLARE_IT\n#include \"ext/use.h\"\n\
             namespace legacy { int by_macro() { return 1; } int m2() { return 2; } }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("src/a.cpp", &[])];
    let fx = zz_fixture_owned(tag, &files, &obs, &[], &["src"], &|_| {}).unwrap();
    // Observed: the spelling file of a macro-made declaration is named too (`ext/mac.h`,
    // whose macro is expanded in the owned `src/a.cpp`): conservative, and the spec does
    // not say which file of a macro-made declaration "declares" it.
    assert_eq!(zz_unlisted(&fx), vec!["ext/mac.h".to_owned(), "ext/use.h".to_owned()]);
}

#[test]
fn zz_review_254_unlisted_reference_only_shapes() {
    // Shapes in an unlisted file, one per fixture: (text, is a declaration under `legacy`).
    let mut rows = Vec::new();
    for (i, (text, declares)) in [
        ("using legacy::t;", false),
        ("namespace L = legacy;", false),
        ("using namespace legacy;", false),
        ("inline int use() { return legacy::t() + legacy::V<long>{}.v; }", false),
        ("template struct legacy::V<int>;", true),
        ("struct G { friend int legacy::t(); };", true),
        ("int legacy::C::m() { return 0; }", true),
    ]
    .iter()
    .enumerate()
    {
        let tag = format!("zz254_refonly_{i}");
        let hdr = format!("#pragma once\n#include \"src/api.h\"\n{text}\n");
        let files: [(&str, &str); 3] = [
            (
                "src/api.h",
                "#pragma once\nnamespace legacy { int t(); template <class T> struct V { T v; }; \
                 struct C { int m(); }; }\n",
            ),
            ("ext/refs.h", &hdr),
            ("src/a.cpp", "#include \"ext/refs.h\"\nnamespace legacy { int t() { return 1; } }\n"),
        ];
        let obs: Vec<(&str, &[&str])> = vec![("src/a.cpp", &[])];
        let fx = zz_fixture_owned(&tag, &files, &obs, &[], &["src"], &|_| {}).unwrap();
        let u = zz_unlisted(&fx);
        rows.push(format!("{text:70} expected_declares={declares} unlisted={u:?}"));
        assert_eq!(!u.is_empty(), *declares, "{tag}: {text} -> {u:?}");
    }
    eprintln!("ZZ254 REFONLY\n{}", rows.join("\n"));
}
#[test]
fn zz_review_254_unlisted_declaring_shapes() {
    // Shapes that do declare under `legacy` in an unlisted file: each must be named.
    for (i, text) in [
        "namespace legacy { extern \"C\" int uc(); }\n",
        "namespace legacy { namespace { inline int anon() { return 0; } } }\n",
        "namespace legacy { static int st() { return 0; } }\n",
        "namespace legacy { using KU = int; }\n",
        "namespace legacy { enum E { e1 }; }\n",
        "template <> struct legacy::V<char> { };\n",
        "namespace legacy { template <class T> concept CC = true; }\n",
    ]
    .iter()
    .enumerate()
    {
        let tag = format!("zz254_decl_shape_{i}");
        let hdr = format!("#pragma once\n#include \"src/api.h\"\n{text}");
        let files: [(&str, &str); 3] = [
            ("src/api.h", "#pragma once\nnamespace legacy { template <class T> struct V; }\n"),
            ("ext/d.h", &hdr),
            ("src/a.cpp", "#include \"ext/d.h\"\nnamespace legacy { int own() { return 1; } }\n"),
        ];
        let obs: Vec<(&str, &[&str])> = vec![("src/a.cpp", &[])];
        let fx = zz_fixture_owned(&tag, &files, &obs, &[], &["src"], &|_| {}).unwrap();
        let u = zz_unlisted(&fx);
        eprintln!("{tag}: {text:?} -> {u:?}");
        assert_eq!(u, vec!["ext/d.h".to_owned()], "{tag}: {text}");
    }
}

// ---------------------------------------------------------------------------
// Narrowing the kitchen sink: which constructs of a rebuilt root opening verify rejects.

#[test]
fn zz_review_254_rebuilt_root_constructs_one_by_one() {
    let mut rows = Vec::new();
    for (i, text) in [
        "int kf();",
        "namespace kalias = ::other;",
        "using ::other::o;",
        "using namespace ::other;",
        "namespace { inline int kanon() { return 0; } }",
        "static_assert(sizeof(int) > 0);",
        "inline namespace kin { inline int kinf() { return 0; } }",
        "static int kst() { return 0; }",
    ]
    .iter()
    .enumerate()
    {
        let tag = format!("zz254_one_{i}");
        let hdr = format!("#pragma once\n#include \"dep/other.h\"\nnamespace legacy {{ {text} }}\n");
        let files: [(&str, &str); 3] = [
            ("dep/other.h", "#pragma once\nnamespace other { inline int o() { return 0; } }\n"),
            ("gen/k.h", &hdr),
            (
                "a.cpp",
                "#include \"gen/k.h\"\nnamespace legacy { int mv() { return 5; } }\n\
                 int main() { return $(legacy::mv|legacy::mv)(); }\n",
            ),
        ];
        let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
        let fx = zz_fixture(&tag, &files, &obs, &[], &|_| {}).unwrap();
        let done = converge_fx(&tag, fx, "");
        let (verdict, _posts) = zz_images(&tag, &done, &obs);
        rows.push(format!(
            "{text:60} stay={} local_kept={} kept={} verdict={verdict}",
            done.out.stay_set.entries.len(),
            done.out.stay_set.local_kept.len(),
            done.out.stay_set.kept.len()
        ));
    }
    eprintln!("ZZ254 ONE-BY-ONE\n{}", rows.join("\n"));
}

// ===========================================================================
// Review 254b (re-check of FR1): new probes.

/// The real pipeline (`migrate_driver::run_case`: plan_unit -> reduce -> apply) on an
/// inline case with `test.txt` lines `lines`; clang 19 on pre and on the applied post.
/// Returns (fold_error, refusals, post compiles, clang diag, post texts).
fn zz_drv(
    tag: &str,
    files: &[(&str, &str)],
    lines: &str,
    tus: &[&str],
) -> (Option<String>, Vec<String>, bool, String, String) {
    let case = common::work_root().join(format!("zz254b-case-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    for (rel, text) in files {
        let p = case.join("pre").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
    }
    let mut t = String::from("run: migrate --from legacy --to acme\nstate: verified\n");
    t.push_str(lines);
    for tu in tus {
        let _ = writeln!(t, "tu: {tu}");
    }
    std::fs::write(case.join("test.txt"), t).unwrap();
    let r = common::migrate_driver::run_case(&case).unwrap_or_else(|e| panic!("{tag}: {e}"));
    let refusals: Vec<String> = r.rendered_refusals.iter().cloned().collect();
    let post_dir = case.join("zz_post");
    let mut posts = Vec::new();
    for (rel, bytes) in &r.actual_post {
        let p = post_dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        posts.push(format!("--- {rel}\n{}", String::from_utf8_lossy(bytes)));
    }
    let cc = compiler();
    let mut ok_all = true;
    let mut diags = String::new();
    for tu in tus {
        let (ok, d) = clang(&cc, &case.join("pre"), tu, &[]);
        assert!(ok, "{tag}: pre {tu} does not compile: {d}");
        let (ok, d) = clang(&cc, &post_dir, tu, &[]);
        ok_all &= ok;
        diags.push_str(&d);
    }
    let posts = posts.join("\n");
    eprintln!(
        "ZZ254B DRV {tag}: fold_error={:?} state={:?} refusals={refusals:?} post_compiles={ok_all}\n{diags}\n{posts}",
        r.fold_error,
        r.edit_set.as_ref().map(|e| e.state)
    );
    (r.fold_error, refusals, ok_all, diags, posts)
}

// Q2: rebuilt files included at different depths, and through a read-only file.
#[test]
fn zz_review_254b_rebuilt_at_depths() {
    let tag = "zz254b_depths";
    let files: [(&str, &str); 7] = [
        ("own/mid.h", "#pragma once\n#include \"own/mid2.h\"\n"),
        ("own/mid2.h", "#pragma once\n#include \"gen/deep.h\"\n"),
        ("gen/deep.h", "#pragma once\n#include \"gen/deeper.h\"\nnamespace legacy { int d1(); }\n"),
        ("gen/deeper.h", "#pragma once\nnamespace legacy { int d2(); }\n"),
        ("dep/ro.h", "#pragma once\n#include \"gen/viaro.h\"\n"),
        ("gen/viaro.h", "#pragma once\nnamespace legacy { int d3(); }\n"),
        (
            "a.cpp",
            "#include \"own/mid.h\"\n#include \"dep/ro.h\"\n\
             namespace legacy { int d1() { return 1; } int d2() { return 2; } int d3() { return 3; } \
             int mv() { return 4; } }\n\
             int main() { return $(legacy::d1|legacy::d1)() + $(legacy::d2|legacy::d2)() + \
             $(legacy::d3|legacy::d3)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let done = converge_fx(tag, fx, "");
    eprintln!("{tag}:\n{}", done.summary());
    assert_eq!(zz_reasons(&done, "legacy::d1"), vec![StayReason::S1gGenerated], "{tag}");
    assert_eq!(zz_reasons(&done, "legacy::d2"), vec![StayReason::S1gGenerated], "{tag}");
    assert!(done.stays("legacy::d3"), "{tag}: d3 via read-only must stay");
    assert!(!done.stays("legacy::mv"), "{tag}");
    zz_plan(&done.fx, "a.cpp", &[], &done.out).unwrap();
    let (verdict, posts) = zz_images(tag, &done, &obs);
    eprintln!("{tag}: verdict {verdict}\n{posts}");
    zz_assert_verified(tag, &verdict, &posts, &done);
}

// Q2: an owned subtree inside a rebuilt tree (longest entry wins: owned), and a rebuilt
// subtree inside it again.
#[test]
fn zz_review_254b_owned_inside_rebuilt_inside_owned() {
    let tag = "zz254b_nest_lists";
    let files: [(&str, &str); 4] = [
        ("gen/own/x.h", "#pragma once\nnamespace legacy { int ox(); }\n"),
        ("gen/own/gen2/z.h", "#pragma once\nnamespace legacy { int oz(); }\n"),
        ("gen/y.h", "#pragma once\nnamespace legacy { int gy(); }\n"),
        (
            "a.cpp",
            "#include \"gen/own/x.h\"\n#include \"gen/own/gen2/z.h\"\n#include \"gen/y.h\"\n\
             namespace legacy { int ox() { return 1; } int oz() { return 2; } int gy() { return 3; } }\n\
             int main() { return $(legacy::ox|legacy::ox)() + $(legacy::oz|legacy::oz)() + \
             $(legacy::gy|legacy::gy)(); }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture_owned(tag, &files, &obs, &["gen/own/gen2"], &["", "gen/own"], &|_| {})
        .unwrap();
    let done = converge_fx(tag, fx, "");
    eprintln!("{tag}:\n{}", done.summary());
    assert!(!done.stays("legacy::ox"), "{tag}: owned inside rebuilt moves");
    assert_eq!(zz_reasons(&done, "legacy::oz"), vec![StayReason::S1gGenerated], "{tag}");
    assert_eq!(zz_reasons(&done, "legacy::gy"), vec![StayReason::S1gGenerated], "{tag}");
    zz_plan(&done.fx, "a.cpp", &[], &done.out).unwrap();
    let lists = [
        ("--owned", ""),
        ("--owned", "gen/own"),
        ("--rebuilt", "gen"),
        ("--rebuilt", "gen/own/gen2"),
    ];
    let (verdict, posts) = zz_images_with(tag, &done, &obs, &lists);
    eprintln!("{tag}: verdict {verdict}\n{posts}");
    zz_assert_verified(tag, &verdict, &posts, &done);
}

// Q2: `--unlisted-readonly` against a declaring generated file (root opening, and a
// fragment inside an owned block).
#[test]
fn zz_review_254b_unlisted_readonly_generated() {
    for (tag, gen_text, a_text) in [
        (
            "zz254b_ul_root",
            "#pragma once\nnamespace legacy { int g1(); }\n",
            "#include \"build/g.h\"\nnamespace legacy { int g1() { return 1; } int mv() { return 2; } }\n\
             int main() { return $(legacy::g1|legacy::g1)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
        (
            "zz254b_ul_frag",
            "inline int g1() { return 1; }\n",
            "namespace legacy {\n#include \"build/g.h\"\nint mv() { return 2; } }\n\
             int main() { return $(legacy::g1|legacy::g1)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ] {
        let files: [(&str, &str); 2] = [("build/g.h", gen_text), ("src/a.cpp", a_text)];
        let obs: Vec<(&str, &[&str])> = vec![("src/a.cpp", &[])];
        let fx = zz_fixture_owned(tag, &files, &obs, &[], &["src"], &|_| {}).unwrap();
        assert_eq!(zz_unlisted(&fx), vec!["build/g.h".to_owned()], "{tag}");
        let mut opts =
            FoldOptions::new(fx.rule.clone(), fx.ownership.clone(), Wraps::Wired, Derived::Unwired);
        opts.unlisted_readonly = true;
        let out = fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts);
        match &out {
            Ok(o) => {
                let names = fx.names();
                let show: Vec<String> = o
                    .stay_set
                    .entries
                    .iter()
                    .map(|e| {
                        let n = names
                            .iter()
                            .find(|(_, k)| **k == e.key)
                            .map_or("?", |(n, _)| n.as_str());
                        format!("{n}:{:?}", e.reasons)
                    })
                    .collect();
                eprintln!(
                    "ZZ254B {tag}: unlisted_root_files={:?} stay={show:?}",
                    o.unlisted_root_files.len()
                );
            }
            Err(e) => eprintln!("ZZ254B {tag}: fold error {e}"),
        }
    }
}

// Real pipeline: `--unlisted-readonly` is not in the driver; the same shapes through the
// driver with `readonly: build` (what --unlisted-readonly means).
#[test]
fn zz_review_254b_drv_readonly_generated_fragment() {
    let files: [(&str, &str); 2] = [
        ("build/g.h", "inline int g1() { return 1; }\n"),
        (
            "src/a.cpp",
            "namespace legacy {\n#include \"build/g.h\"\nint mv() { return 2; } }\n\
             int main() { return legacy::g1() + legacy::mv(); }\n",
        ),
    ];
    let (_fe, _r, ok, d, posts) = zz_drv(
        "ro_frag",
        &files,
        "owned: src\nreadonly: build\n",
        &["src/a.cpp"],
    );
    assert!(ok, "ro_frag: post does not compile\n{d}\n{posts}");
}

// Q2: macros defined in a rebuilt file and expanded in owned code (real pipeline + clang).
#[test]
fn zz_review_254b_drv_rebuilt_macro_opens_owned_block() {
    let files: [(&str, &str); 2] = [
        ("gen/cfg.h", "#pragma once\n#define LEGACY_BEGIN namespace legacy {\n#define LEGACY_END }\n"),
        (
            "a.cpp",
            "#include \"gen/cfg.h\"\nLEGACY_BEGIN int mf() { return 1; } LEGACY_END\n\
             namespace legacy { int mv() { return 2; } }\n\
             int main() { return legacy::mf() + legacy::mv(); }\n",
        ),
    ];
    let (_fe, _r, ok, d, posts) = zz_drv("mac_open", &files, "rebuilt: gen\n", &["a.cpp"]);
    assert!(ok, "mac_open: post does not compile\n{d}\n{posts}");
}

#[test]
fn zz_review_254b_drv_rebuilt_macro_qualified_definition() {
    let files: [(&str, &str); 3] = [
        ("api.h", "#pragma once\nnamespace legacy { int q(); int mv(); }\n"),
        ("gen/m.h", "#pragma once\n#define DEF_Q int legacy::q() { return 1; }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/m.h\"\nDEF_Q\n\
             namespace legacy { int mv() { return 2; } }\n\
             int main() { return legacy::q() + legacy::mv(); }\n",
        ),
    ];
    let (_fe, _r, ok, d, posts) = zz_drv("mac_qdef", &files, "rebuilt: gen\n", &["a.cpp"]);
    assert!(ok, "mac_qdef: post does not compile\n{d}\n{posts}");
}

#[test]
fn zz_review_254b_drv_rebuilt_macro_declares_in_owned_block() {
    let files: [(&str, &str); 2] = [
        ("gen/m.h", "#pragma once\n#define DECL_MEMBERS int dm1(); int dm2();\n"),
        (
            "a.cpp",
            "#include \"gen/m.h\"\nnamespace legacy { DECL_MEMBERS int dm1() { return 1; } \
             int dm2() { return 2; } }\nint main() { return legacy::dm1() + legacy::dm2(); }\n",
        ),
    ];
    let (_fe, _r, ok, d, posts) = zz_drv("mac_decl", &files, "rebuilt: gen\n", &["a.cpp"]);
    assert!(ok, "mac_decl: post does not compile\n{d}\n{posts}");
}

// An owned macro expanded inside a rebuilt file opens a root there: the owned macro body
// is shared by a rebuilt root (stays, S1g) and an owned block with a mover.
#[test]
fn zz_review_254b_drv_owned_macro_opens_rebuilt_root() {
    let files: [(&str, &str); 3] = [
        ("own_mac.h", "#pragma once\n#define OPEN_LEGACY namespace legacy {\n"),
        ("gen/g.h", "#pragma once\n#include \"own_mac.h\"\nOPEN_LEGACY int g(); }\n"),
        (
            "a.cpp",
            "#include \"gen/g.h\"\nOPEN_LEGACY int g() { return 1; } int mv() { return 2; } }\n\
             int main() { return legacy::g() + legacy::mv(); }\n",
        ),
    ];
    let (_fe, _r, ok, d, posts) = zz_drv("own_mac_gen", &files, "rebuilt: gen\n", &["a.cpp"]);
    assert!(ok, "own_mac_gen: post does not compile\n{d}\n{posts}");
}

// Same, owned macro used only by a mover-only owned block and by the rebuilt root.
#[test]
fn zz_review_254b_drv_owned_macro_shared_with_rebuilt_root_movers_only() {
    let files: [(&str, &str); 4] = [
        ("own_mac.h", "#pragma once\n#define OPEN_LEGACY namespace legacy {\n"),
        ("gen/g.h", "#pragma once\n#include \"own_mac.h\"\nOPEN_LEGACY int g(); }\n"),
        ("b.h", "#pragma once\n#include \"own_mac.h\"\nOPEN_LEGACY inline int mv() { return 2; } }\n"),
        (
            "a.cpp",
            "#include \"gen/g.h\"\n#include \"b.h\"\nnamespace legacy { int g() { return 1; } }\n\
             int main() { return legacy::g() + legacy::mv(); }\n",
        ),
    ];
    let (_fe, _r, ok, d, posts) = zz_drv("own_mac_gen2", &files, "rebuilt: gen\n", &["a.cpp"]);
    assert!(ok, "own_mac_gen2: post does not compile\n{d}\n{posts}");
}

// Real pipeline: the round-1 kitchen sink and the dual/qualdef shapes through plan_unit +
// apply (not the reference rewriter).
#[test]
fn zz_review_254b_drv_rebuilt_root_basic_shapes() {
    let cases: Vec<(&str, Vec<(&str, &str)>)> = vec![
        (
            "dual",
            vec![
                ("gen/gen.h", "#pragma once\nnamespace legacy { int dual(); }\n"),
                (
                    "a.cpp",
                    "#include \"gen/gen.h\"\nnamespace legacy { int dual() { return 1; } int mover() { return 2; } }\n\
                     int main() { return legacy::dual() + legacy::mover(); }\n",
                ),
            ],
        ),
        (
            "qualdef",
            vec![
                ("api.h", "#pragma once\nnamespace legacy { int q(); int other(); }\n"),
                ("gen/q.inc", "int legacy::q() { return 1; }\n"),
                (
                    "a.cpp",
                    "#include \"api.h\"\n#include \"gen/q.inc\"\nnamespace legacy { int other() { return 2; } }\n\
                     int main() { return legacy::q() + legacy::other(); }\n",
                ),
            ],
        ),
        (
            "class_member_ool",
            vec![
                ("api.h", "#pragma once\nnamespace legacy { struct C { int m(); }; int mv(); }\n"),
                ("gen/c.inc", "namespace legacy { int C::m() { return 1; } }\n"),
                (
                    "a.cpp",
                    "#include \"api.h\"\n#include \"gen/c.inc\"\nnamespace legacy { int mv() { return 2; } }\n\
                     int main() { legacy::C c; return c.m() + legacy::mv(); }\n",
                ),
            ],
        ),
        (
            "fwd_class",
            vec![
                ("gen/fwd.h", "#pragma once\nnamespace legacy { struct Big; int use(Big*); }\n"),
                (
                    "a.cpp",
                    "#include \"gen/fwd.h\"\nnamespace legacy { struct Big { int v = 1; }; int use(Big* b) { return b->v; } int mv() { return 2; } }\n\
                     int main() { legacy::Big b; return legacy::use(&b) + legacy::mv(); }\n",
                ),
            ],
        ),
        (
            "friend_in_rebuilt_class",
            vec![
                ("api.h", "#pragma once\nnamespace legacy { int fr(int); int mv(); }\n"),
                ("gen/f.h", "#pragma once\n#include \"api.h\"\nstruct G { friend int legacy::fr(int); };\n"),
                (
                    "a.cpp",
                    "#include \"gen/f.h\"\nnamespace legacy { int fr(int x) { return x; } int mv() { return 2; } }\n\
                     int main() { return legacy::fr(1) + legacy::mv(); }\n",
                ),
            ],
        ),
    ];
    let mut bad = Vec::new();
    for (tag, files) in &cases {
        let (_fe, _r, ok, d, posts) = zz_drv(tag, files, "rebuilt: gen\n", &["a.cpp"]);
        if !ok {
            bad.push(format!("{tag}: {d}\n{posts}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n====\n"));
}

// SF1 continued: more constructs in a rebuilt root opening, one by one, through verify.
#[test]
fn zz_review_254b_rebuilt_root_constructs_two() {
    let mut rows = Vec::new();
    let mut bad = Vec::new();
    for (i, text) in [
        "using enum ::other::OE;",
        "asm(\"\");",
        "extern \"C\" { int kc_fn(); }",
        "static union { int kau; };",
        "inline int kvar = 0;",
        "namespace kn::km { inline int kz() { return 0; } }",
        "namespace { using namespace ::other; }",
        "namespace { using ::other::o; }",
        "template <class T> struct KT2 { T t; }; template struct KT2<int>;",
        "template <class T> constexpr int kvt = 1; template <> constexpr int kvt<char> = 2;",
        "struct KB { int b; }; struct KD : KB { using KB::b; };",
        "namespace knest { using namespace ::other; static_assert(true); }",
        "using OE2 = ::other::OE; using enum OE2;",
        "namespace { union { int kau2; }; }",
        "struct KS2 { union { int a; float b; }; };",
    ]
    .iter()
    .enumerate()
    {
        let tag = format!("zz254b_two_{i}");
        let hdr = format!("#pragma once\n#include \"dep/other.h\"\nnamespace legacy {{ {text} }}\n");
        let files: [(&str, &str); 3] = [
            (
                "dep/other.h",
                "#pragma once\nnamespace other { inline int o() { return 0; } enum class OE { x }; \
                 template <class T> struct TT { T t; }; }\n",
            ),
            ("gen/k.h", &hdr),
            (
                "a.cpp",
                "#include \"gen/k.h\"\nnamespace legacy { int mv() { return 5; } }\n\
                 int main() { return $(legacy::mv|legacy::mv)(); }\n",
            ),
        ];
        let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
        let fx = match zz_fixture(&tag, &files, &obs, &[], &|_| {}) {
            Ok(fx) => fx,
            Err(e) => {
                rows.push(format!("{text:70} extract error {e}"));
                bad.push(tag);
                continue;
            }
        };
        let done = converge_fx(&tag, fx, "");
        let plan = zz_plan(&done.fx, "a.cpp", &[], &done.out);
        let (verdict, _posts) = zz_images(&tag, &done, &obs);
        rows.push(format!(
            "{text:70} mv_moves={} kept={} local_kept={} plan={:?} verdict={verdict}",
            !done.stays("legacy::mv"),
            done.out.stay_set.kept.len(),
            done.out.stay_set.local_kept.len(),
            plan.err()
        ));
        if verify_target() && verdict != "verified" {
            bad.push(tag);
        }
    }
    eprintln!("ZZ254B CONSTRUCTS-TWO\n{}", rows.join("\n"));
    assert!(bad.is_empty(), "{bad:?}\n{}", rows.join("\n"));
}

// SF1 class, still open: an anonymous union at namespace scope in a rebuilt root opening.
#[test]
fn zz_review_254b_rebuilt_root_static_anonymous_union_verify() {
    for (tag, text) in [
        ("zz254b_anon_union_static", "static union { int kau; };"),
        ("zz254b_anon_union_unnamed_ns", "namespace { union { int kau2; }; }"),
    ] {
        let hdr = format!("#pragma once\nnamespace legacy {{ {text} }}\n");
        let files: [(&str, &str); 2] = [
            ("gen/k.h", &hdr),
            (
                "a.cpp",
                "#include \"gen/k.h\"\nnamespace legacy { int mv() { return 5; } }\n\
                 int main() { return $(legacy::mv|legacy::mv)(); }\n",
            ),
        ];
        let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
        let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
        let done = converge_fx(tag, fx, "");
        eprintln!(
            "{tag}:\n{}kept {:?}\nlocal_kept {:?}",
            done.summary(),
            done.out.stay_set.kept,
            done.out.stay_set.local_kept
        );
        assert!(!done.stays("legacy::mv"), "{tag}");
        zz_plan(&done.fx, "a.cpp", &[], &done.out).unwrap();
        let (verdict, posts) = zz_images(tag, &done, &obs);
        zz_assert_verified(tag, &verdict, &posts, &done);
    }
}

// A declaration spelled in a rebuilt file's macro and expanded in owned code: OWN-G3 reads
// the expansion file (owned), so the unit moves, while its spelling (`legacy::`, or the
// whole opening) is in a file Slip never edits.
#[test]
fn zz_review_254b_rebuilt_macro_qualified_definition_expanded_in_owned() {
    let tag = "zz254b_mac_qdef";
    let files: [(&str, &str); 3] = [
        ("api.h", "#pragma once\nnamespace legacy { int q(); int mv(); }\n"),
        ("gen/m.h", "#pragma once\n#define DEF_Q int legacy::q() { return 1; }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/m.h\"\nDEF_Q\n\
             namespace legacy { int mv() { return 2; } }\n\
             int main() { return $(legacy::q|legacy::q)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let done = converge_fx(tag, fx, "");
    eprintln!("{tag}: q stays={}\n{}", done.stays("legacy::q"), done.summary());
    zz_plan(&done.fx, "a.cpp", &[], &done.out).unwrap_or_else(|e| panic!("{tag}: plan: {e}"));
    let (verdict, posts) = zz_images(tag, &done, &obs);
    zz_assert_verified(tag, &verdict, &posts, &done);
}

#[test]
fn zz_review_254b_rebuilt_macro_whole_opening_expanded_in_owned() {
    let tag = "zz254b_mac_open_decl";
    let files: [(&str, &str); 3] = [
        ("gen/m.h", "#pragma once\n#define GEN_DECLS namespace legacy { int gd(); }\n"),
        ("dep/user.h", "#pragma once\nint use_gd();\n"),
        (
            "a.cpp",
            "#include \"gen/m.h\"\nGEN_DECLS\n\
             namespace legacy { int gd() { return 1; } int mv() { return 2; } }\n\
             int main() { return $(legacy::gd|legacy::gd)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let done = converge_fx(tag, fx, "");
    eprintln!("{tag}: gd stays={}\n{}", done.stays("legacy::gd"), done.summary());
    let plan = zz_plan(&done.fx, "a.cpp", &[], &done.out);
    eprintln!("{tag}: plan {plan:?}");
    let (verdict, posts) = zz_images(tag, &done, &obs);
    eprintln!("{tag}: verdict {verdict}\n{posts}");
    zz_assert_verified(tag, &verdict, &posts, &done);
}

// Control for zz254b_depths: the same read-only cut over an OWNED header (no rebuilt file):
// does verify reject the d3 shape without WP-254 in play?
#[test]
fn zz_review_254b_readonly_cut_owned_header_control() {
    let tag = "zz254b_ro_cut_ctl";
    let files: [(&str, &str); 3] = [
        ("dep/ro.h", "#pragma once\n#include \"own/viaro.h\"\n"),
        ("own/viaro.h", "#pragma once\nnamespace legacy { int d3(); }\n"),
        (
            "a.cpp",
            "#include \"dep/ro.h\"\n\
             namespace legacy { int d3() { return 3; } int mv() { return 4; } }\n\
             int main() { return $(legacy::d3|legacy::d3)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let fx = zz_fixture(tag, &files, &obs, &[], &|_| {}).unwrap();
    let done = converge_fx(tag, fx, "");
    eprintln!("{tag}:\n{}", done.summary());
    let (verdict, posts) =
        zz_images_with(tag, &done, &obs, &[("--owned", ""), ("--readonly", "dep")]);
    eprintln!("{tag}: verdict {verdict}\n{posts}");
}

/// Review-254c probes (local, not for merge).
#[path = "new.rs"]
mod zz_review254c_new;
