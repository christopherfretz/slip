//! zz probes, review 180p1c (WP-180 P1c, design 180r3). Not for merge.
//! clang 19 proofs: `/Volumes/AgentWork/slip-helper/.build/review-180-p1c/cxx/` (`proofs.txt`);
//! every case is here 0 / dep 1 there.
#![allow(clippy::all, clippy::pedantic, dead_code, unused)]
use std::path::Path;
use slip_digest::{Cause, Detail, Options, Output, ReadOnly, ReadOnlyFiles};
use slip_model::keys::RuleTable;
use slip_model::transform::Ownership;

fn wp180_disk_digest(
    root: &Path,
    main_rel: &str,
    extra_argv: &[&[u8]],
    check_inc: impl FnOnce(&slip_kiln::inclusions::Inclusions) + Send,
) -> (Output, slip_model::Digest) {
    let (out, order_key) = wp180_disk_try(root, main_rel, extra_argv, check_inc);
    (out.expect("ok parse"), order_key)
}

/// As [`wp180_disk_digest`]; `None` when the front end failed the unit.
fn wp180_disk_try(
    root: &Path,
    main_rel: &str,
    extra_argv: &[&[u8]],
    check_inc: impl FnOnce(&slip_kiln::inclusions::Inclusions) + Send,
) -> (Option<Output>, slip_model::Digest) {
    use slip_kiln::{ParseOptions, parse_observer_with};
    use slip_model::hash::content_digest;
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};
    use slip_model::{Command, FileRef, Language, Observer, Phase};

    let real_root = std::fs::canonicalize(root).unwrap();
    let main_path = root.join(main_rel);
    let main_src = std::fs::read_to_string(&main_path).unwrap();
    let real_main = std::fs::canonicalize(&main_path).unwrap();
    let real_main_bytes = real_main.as_os_str().as_encoded_bytes().to_vec();
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).expect("table");
    let ownership = Ownership {
        owned: vec![real_root.as_os_str().as_encoded_bytes().to_vec()],
        readonly: vec![real_root.join("dep").as_os_str().as_encoded_bytes().to_vec()],
        rebuilt: Vec::new(),
    };
    let mut argv = vec![b"clang++".to_vec(), b"-std=c++20".to_vec()];
    argv.extend(extra_argv.iter().map(|a| (*a).to_vec()));
    argv.push(b"-c".to_vec());
    argv.push(real_main_bytes.clone());
    let command = Command {
        directory: real_root.as_os_str().as_encoded_bytes().to_vec(),
        argv,
        env: Vec::new(),
    };
    let obs = Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef {
            path: real_main_bytes,
            size: main_src.len() as u64,
            content: content_digest(main_src.as_bytes()),
        },
        cost_hint: main_src.len() as u64,
        origins: Vec::new(),
    };
    let mut p_opts = ParseOptions::default();
    p_opts.pp_record = true;
    p_opts.written = true;
    let res = parse_observer_with(&obs, Phase::Verify, 1, p_opts, |unit| {
        check_inc(unit.inclusions().expect("pp_record enabled"));
        let subject = |p: &[u8]| p.to_vec();
        let subj_id = |f: slip_kiln::kiln::source::FileId| {
            unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
        };
        let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subj_id);
        let d_opts = Options {
            rules: &table,
            read_only: ReadOnly::files(&ro),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: true,
            reach_net: false,
            owned_lists: false,
        };
        slip_digest::map::digest_unit(unit, &d_opts, &subject).expect("digest")
    })
    .expect("parse")
    .1;
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();
    (res, order_key)
}


/// A fresh real-disk case directory `<CARGO_TARGET_TMPDIR>/<name>` with
/// `own/` and `dep/` (read-only under [`wp180_disk_digest`]).
fn wp180_fr3_case(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    for (path, text) in files {
        std::fs::write(root.join(path), text).unwrap();
    }
    root
}

/// WP-180 fix round 3, SF-C1 (review C probes K1, K2, K3) and the

const R180_OWN: &str = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
const R180_MAIN: &str =
    "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
const R180_HOOKS_MAIN: &str = "#include \"own/hooks.h\"\n#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
/// The tail of every `dep.h`: the group the head's last line opens hides an
/// inclusion of the owned header and a declaration that uses it.
const R180_TAIL: &str =
    "#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n";

fn r180_push(n: &str) -> String {
    format!("#pragma push_macro(\"{n}\")\n")
}

fn r180_pop(n: &str) -> String {
    format!("#pragma pop_macro(\"{n}\")\n")
}

/// The outcome of one case: whether `<order>` was refused by rule (2), and
/// the counted sites `(file tail, line, count, macros)`.
struct R180 {
    refused: bool,
    sites: Vec<(String, u64, u64, Vec<String>)>,
    /// The refusal's opener `(file tail, line)`, when one was recorded.
    opener: Option<(String, u64)>,
}

/// Digests `main` (default [`R180_MAIN`]) with `dep/dep.h = head + R180_TAIL`
/// and the extra owned files, under `argv`.
fn r180_case(
    name: &str,
    head: &str,
    extra: &[(&str, &str)],
    main: Option<&str>,
    argv: &[&[u8]],
) -> R180 {
    r180_whole(name, &format!("{head}{R180_TAIL}"), extra, main, argv)
}

/// As [`r180_case`], with `dep/dep.h` given whole (no tail).
fn r180_whole(
    name: &str,
    dep: &str,
    extra: &[(&str, &str)],
    main: Option<&str>,
    argv: &[&[u8]],
) -> R180 {
    let mut files: Vec<(&str, &str)> =
        vec![("own/own.h", R180_OWN), ("dep/dep.h", dep), ("main.cpp", main.unwrap_or(R180_MAIN))];
    files.extend_from_slice(extra);
    let root = wp180_fr3_case(&format!("wp180r-{name}"), &files);
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", argv, |_| {});
    let wa1 = Cause::Unsupported("ownership/skipped-group-reads-owned-macro");
    let refused = out.causes.iter().any(|(k, c)| *k == ok && *c == wa1);
    let sites = out
        .cmdline_skipped_groups
        .iter()
        .map(|g| {
            let f = String::from_utf8_lossy(&g.file);
            let tail = f.rsplit('/').next().unwrap_or(&f).to_owned();
            (tail, g.line, g.count, g.macros.clone())
        })
        .collect();
    let opener = out.skipped_group_opener.as_ref().map(|(f, line, _)| {
        let f = String::from_utf8_lossy(f);
        (f.rsplit('/').next().unwrap_or(&f).to_owned(), *line)
    });
    R180 { refused, sites, opener }
}

/// The line of a head's last line (the conditional whose group the tail closes).
fn r180_line(head: &str) -> u64 {
    head.lines().count() as u64
}


// ---------------------------------------------------------------------------
// Probes. `want`: true = must be refused (a WA if accepted, unless named).

fn report(name: &str, r: &R180, want: &str) {
    eprintln!(
        "ZZ {name:18} refused={} opener={:?} sites={:?}   [expect: {want}]",
        r.refused, r.opener, r.sites
    );
}

const POPM: &str = "#define OWN_HOOK _Pragma(\"pop_macro(\\\"M\\\")\")\n";

#[test]
fn zz_review180p1c_probes() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    let hm = Some(R180_HOOKS_MAIN);
    let hk = ("own/hooks.h", "#define OWN_HOOK\n");
    let c = |n: &str, head: &str, extra: &[(&str, &str)], main: Option<&str>, want: &str| {
        let r = r180_case(&format!("zzp1c-{n}"), head, extra, main, &[]);
        report(n, &r, want);
        r
    };
    let w = |n: &str, dep: &str, extra: &[(&str, &str)], main: Option<&str>, want: &str| {
        let r = r180_whole(&format!("zzp1c-{n}"), dep, extra, main, &[]);
        report(n, &r, want);
        r
    };
    // ---- G1 ----
    c("g1_wide", "#define M 0\n_Pragma(L\"push_macro(\\\"M\\\")\")\n#undef M\n#define M 1\nOWN_HOOK\n#if !M\n", &[hk], hm, "refused (G1)");
    c("g1_hasinc", &format!("#define M \"b.h\"\n{p}#undef M\n#define M \"nonexist.h\"\nOWN_HOOK\n#if __has_include(M)\n"), &[hk, ("dep/b.h", "")], hm, "refused (G1)");
    c("g1_strprag", "#define PRAG(x) _Pragma(#x)\n#define SAVE(n) PRAG(push_macro(#n))\n#define M 0\nSAVE(M)\n#undef M\n#define M 1\nOWN_HOOK\n#if !M\n", &[hk], hm, "refused (G1)");
    c("g1_j1b_ro", &format!("#define S \"X\"\n{}#undef S\n#define S \"M\"\nOWN_HOOK\n{}#define M 0\n#pragma push_macro(S)\n#undef M\n#define M 1\n#pragma pop_macro(S)\n#if !M\n", r180_push("S"), r180_pop("S")), &[hk], hm, "J1B class (accepted?)");
    // ---- G2 ----
    c("g2_ownfn", "enum { e = OWN_NEXT() };\n#if __COUNTER__ == 0\n", &[("own/hooks.h", "#define OWN_NEXT() __COUNTER__\n")], hm, "refused (G2)");
    c("g2_line_file", "#line 1 OWN_FILE\n#if __has_include(__FILE__)\n", &[("own/hooks.h", "#define OWN_FILE \"nonexist.h\"\n"), ("dep/b.h", "")], hm, "refused? (__FILE__ not in G2)");
    c("g2_line_file_ev", &format!("#define FN \"b.h\"\n{}#undef FN\n#define FN \"nonexist.h\"\nOWN_HOOK\n#line 1 FN\n#if __has_include(__FILE__)\n", r180_push("FN")), &[hk, ("dep/b.h", "")], hm, "refused? (evented FN via #line -> __FILE__)");
    c("g2_line_file_infl", "#if OWN_X\n#line 1 \"nonexist.h\"\n#else\n#line 1 \"b.h\"\n#endif\n#if __has_include(__FILE__)\n", &[("own/hooks.h", "#define OWN_X 1\n"), ("dep/b.h", "")], hm, "refused? (influenced #line -> __FILE__)");
    {
        let main = "#include \"own/own.h\"\nint u(acme::T* p) { return p->v; }\n";
        let r = r180_case("zzp1c-g2_il_include", "#if __INCLUDE_LEVEL__ > 1\n", &[("dep/detail.h", "#include \"dep.h\"\n")], Some(main), &[b"-include", b"dep/dep.h"]);
        report("g2_il_include", &r, "refused (G2)");
    }
    // ---- G3 ----
    let b2 = [("dep/a.h", ""), ("dep/b2.h", "#define FEATURE 1\n")];
    c("g3_next", "#include_next OWN_HDR\n#if !FEATURE\n", &[("own/hooks.h", "#define OWN_HDR \"b2.h\"\n"), b2[0], b2[1]], hm, "refused (G3)");
    c("g3_wrapped", "#include OWN_HDR\n#if !FEATURE\n", &[("own/hooks.h", "#define OWN_HDR \"b2.h\"\n"), ("own/wrap.h", "#include \"../dep/dep.h\"\n"), b2[0], b2[1]],
      Some("#include \"own/hooks.h\"\n#include \"own/own.h\"\n#include \"own/wrap.h\"\nint u(acme::T* p) { return p->v; }\n"), "refused (G3)");
    c("g3_evented_op", &format!("#define HDR \"a.h\"\n{}#undef HDR\n#define HDR \"b2.h\"\nOWN_HOOK\n#include HDR\n#if !FEATURE\n", r180_push("HDR")), &[hk, b2[0], b2[1]], hm, "refused (G3)");
    c("g3_extra_tok", &format!("#define M 0\n{p}#undef M\n#define M 1\n#include \"a.h\" OWN_HOOK\n#if !M\n"), &[hk, b2[0], b2[1]], hm, "refused (G1/G3)");
    // ---- G4 ----
    let gp = "#ifndef DEP_G\n#define DEP_G\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#endif\n";
    let op = "#pragma once\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
    let ip = "#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
    let ev = format!("#define M 1\n{p}#undef M\n#define M 0\nOWN_HOOK\n");
    w("g4_skipundef", "#define PASS 1\n#include \"g.h\"\n#undef PASS\n#define PASS 2\n#if OWN_X\n#else\n#undef DEP_G\n#endif\n#include \"g.h\"\n", &[("own/hooks.h", "#define OWN_X 1\n"), ("dep/g.h", gp)], hm, "limit (ii) (accepted)");
    w("g4_infl_entry", &format!("{ev}#define PASS 1\n#if !M\n#include \"g.h\"\n#endif\n#undef PASS\n#define PASS 2\n#include \"g.h\"\n"), &[hk, ("dep/g.h", gp)], hm, "refused (G4 via influence)");
    w("g4_counter", "#define PASS 1\n#include \"g.h\"\n#undef PASS\n#define PASS 2\n#undef DEP_G\n#if __COUNTER__ != 0\n#define DEP_G\n#endif\n#include \"g.h\"\n", &[("own/hooks.h", "enum { own_e = __COUNTER__ };\n"), ("dep/g.h", gp)], hm, "refused (G4 via G2 influence)");
    w("g4_once_ev", &format!("{ev}#define PASS 1\n#if !M\n#include \"o.h\"\n#endif\n#undef PASS\n#define PASS 2\n#include \"o.h\"\n"), &[hk, ("dep/o.h", op)], hm, "refused? (once skip after influenced entry)");
    w("g4_once_own", "#define PASS 1\n#if OWN_X\n#include \"o.h\"\n#endif\n#undef PASS\n#define PASS 2\n#include \"o.h\"\n", &[("own/hooks.h", "#define OWN_X 1\n"), ("dep/o.h", op)], hm, "refused? (once skip after influenced entry, owned read)");
    w("g4_import_ev", &format!("{ev}#define PASS 1\n#if !M\n#import \"i.h\"\n#endif\n#undef PASS\n#define PASS 2\n#import \"i.h\"\n"), &[hk, ("dep/i.h", ip)], hm, "refused? (#import skip after influenced entry)");
    // ---- L7 ----
    let l7 = format!("#define M 0\n{p}#undef M\n#define M 1\nOWN_HOOK\n");
    c("l7_define", &format!("{l7}#if !M\n#define FEATURE 1\n#endif\n#if FEATURE\n"), &[hk], hm, "limit (ii) (accepted)");
    w("l7_guard", &format!("#define PASS 1\n#include \"g.h\"\n#undef PASS\n#define PASS 2\n{l7}#if !M\n#undef DEP_G\n#endif\n#include \"g.h\"\n"), &[hk, ("dep/g.h", gp)], hm, "limit (ii) (accepted)");
    c("l7_hasinc", &format!("{l7}#if !M\n#define HDR \"b.h\"\n#endif\n#ifndef HDR\n#define HDR \"nonexist.h\"\n#endif\n#if __has_include(HDR)\n"), &[hk, ("dep/b.h", "")], hm, "limit (ii) (accepted)");
    c("l7_nested", &format!("{l7}#ifdef M\n#if !M\n#define FEATURE 1\n#endif\n#endif\n#if FEATURE\n"), &[hk], hm, "limit (ii) (accepted)");
}

/// Candidate killers for the surviving mutants R2, R3, R4.
#[test]
fn zz_review180p1c_mutant_killers() {
    let mut bad = Vec::new();
    let mut chk = |n: &str, r: R180| {
        report(n, &r, "refused");
        if !r.refused {
            bad.push(n.to_owned());
        }
    };
    // R2: a state-builtin read in a tainted own file's reads_earlier_self skip (eg1 with __COUNTER__).
    let g = "#if __COUNTER__ < 1 && !defined(OWN_G)\n#define OWN_G 1\n\
             namespace acme { struct G { int v; }; }\n#endif\n";
    let main = "#include \"own/g.h\"\n#include \"dep/dep.h\"\nint u(acme::G* p) { return p->v; }\n";
    let tail = "#include \"../own/g.h\"\nnamespace dep_ns { void k(); }\n";
    chk("k_r2", r180_whole("zzp1c-k_r2", tail, &[("own/g.h", g)], Some(main), &[]));
    // R3: a computed include in read-only context whose row is a once / guard skip.
    let hm = Some(R180_HOOKS_MAIN);
    let head = "#include \"a.h\"\n#include OWN_HDR\n#if FEATURE\n";
    let hooks = ("own/hooks.h", "#define OWN_HDR \"a.h\"\n");
    let b2 = ("dep/b2.h", "#define FEATURE 1\n");
    chk("k_r3_once", r180_case("zzp1c-k_r3_once", head, &[hooks, ("dep/a.h", "#pragma once\n"), b2], hm, &[]));
    chk(
        "k_r3_guard",
        r180_case("zzp1c-k_r3_guard", head, &[hooks, ("dep/a.h", "#ifndef A_H\n#define A_H\n#endif\n"), b2], hm, &[]),
    );
    // R4: an unordered stream (a _Pragma under a conditional in a macro argument) and a clean guard skip.
    let dep = "#define A 1\n#define ID(x) x\nID(\n#ifdef A\n_Pragma(\"push_macro(\\\"Q\\\")\")\n#endif\n)\n\
               #include \"g.h\"\n#include \"g.h\"\n#ifdef Q\n#endif\nnamespace dep_ns { void k(); }\n";
    let gh = ("dep/g.h", "#ifndef G_H\n#define G_H\n#endif\n");
    chk("k_r4", r180_whole("zzp1c-k_r4", dep, &[gh], None, &[]));
    let ctl = "#include \"g.h\"\n#include \"g.h\"\n#ifdef Q\n#endif\nnamespace dep_ns { void k(); }\n";
    let r = r180_whole("zzp1c-k_r4_ctl", ctl, &[gh], None, &[]);
    report("k_r4_ctl", &r, "accepted");
    assert!(bad.is_empty(), "not refused: {bad:?}");
}
