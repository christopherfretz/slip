//! zz probes, re-check review 247c (WP-247 FR1: command-line once and guard skips counted). Not for merge.
//! clang 19 proofs in `zz_review-247c-cxx/` (`proof.py`, `cases.py`, `proofs.txt`).
#![allow(clippy::all, clippy::pedantic, dead_code, unused)]
use std::fmt::Write as _;
use std::path::Path;
use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, ReadOnlyFiles};
use slip_model::keys::RuleTable;
use slip_model::transform::Ownership;

/// Digest of `root/main.cpp`; `dump` gets a text dump of the stream and the record.
fn digest(root: &Path, extra_argv: &[&[u8]], dump: &mut String) -> (Option<Output>, slip_model::Digest) {
    use slip_kiln::{ParseOptions, parse_observer_with};
    use slip_model::hash::content_digest;
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};
    use slip_model::{Command, FileRef, Language, Observer, Phase};
    let real_root = std::fs::canonicalize(root).unwrap();
    let main_path = root.join("main.cpp");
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
    let (_shard, res) = parse_observer_with(&obs, Phase::Verify, 1, p_opts, |unit| {
        let inc = unit.inclusions().expect("pp_record enabled").clone();
        let sm = unit.sm();
        let pos = |l: slip_kiln::kiln::source::Loc| {
            sm.line_col(l).map_or("?".to_owned(), |p| {
                let path = unit.real_path(p.file).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
                let tail: Vec<&str> = path.rsplit('/').take(2).collect();
                format!("{}/{}:{}", tail.get(1).unwrap_or(&""), tail[0], p.line)
            })
        };
        let s = &inc.stream;
        let _ = writeln!(dump, "unordered={}", s.unordered);
        for (i, x) in s.incs.iter().enumerate() {
            let _ = writeln!(dump, "  inc {i}: ctx={:?} at={:?} file={:?} computed={} outcome={:?}",
                x.ctx, x.at.map(|f| f.index()), x.file.map(|f| f.index()), x.computed, x.outcome);
        }
        for e in &s.events {
            if matches!(e.kind, slip_kiln::inclusions::PpEventKind::Once) {
                let _ = writeln!(dump, "  Once event ctx={:?} file={:?}", e.ctx, e.file.map(|f| f.index()));
            }
        }
        if let Some(rec) = unit.pp_record() {
            for &o in rec.onces() {
                let c = rec.cond_at(sm, o);
                let _ = writeln!(dump, "  record once at {} macro={} cond_at={:?} cond_prov={:?}", pos(o), o.is_macro(),
                    c.map(|c| pos(rec.cond(c).hash)), c.map(|c| rec.cond_provenance(c)));
            }
            for x in rec.incs() {
                let _ = writeln!(dump, "  record inc at {} file={:?} outcome={:?} prov={:?} source={:?}", pos(x.hash),
                    x.file.map(|f| f.index()), x.outcome, x.provenance, x.source);
            }
        }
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
        slip_digest::map::with_input(unit, &subject, |input| {
            slip_digest::digest(&Input { inclusions: Some(&inc), ..*input }, &d_opts)
        })
        .expect("digest")
    })
    .expect("parse");
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();
    (res, order_key)
}

const OWN: &str = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
const HMAIN: &str = "#include \"own/hooks.h\"\n#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
const WMAIN: &str = "#include \"own/hooks.h\"\n#include \"own/own.h\"\n#include \"dep/dep.h\"\n#include \"own/w.h\"\nint u(acme::T* p) { return p->v; }\n";
const OP: &str = "#pragma once\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
const IP: &str = "#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
const GP: &str = "#ifndef G_H\n#define G_H\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#endif\n";
const GS: &str = "#ifndef G_H\n#define G_H\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n";
const HK: (&str, &str) = ("own/hooks.h", "#define OWN_HOOK\n");
const X1: (&str, &str) = ("own/hooks.h", "#define OWN_X 1\n");
const TWICE: &str = "#include \"o.h\"\n#include \"o.h\"\n";
const GTWICE: &str = "#include \"g.h\"\n#include \"g.h\"\n";

fn once_if(c: &str) -> String {
    format!("#if {c}\n#pragma once\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n")
}
fn deep(t: &str) -> String { t.replace("../own/own.h", "../../own/own.h") }
fn guard_if(c: &str) -> String {
    format!("#ifndef G_H\n#if {c}\n#define G_H\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n")
}

struct R { name: String, refused: bool, causes: Vec<String>, opener: Option<(String, u64)>, sites: usize, cmdline: u64, dump: String }

fn run(name: &str, dep: &str, extra: &[(&str, &str)], main: &str, argv: &[&[u8]], links: &[(&str, &str)]) -> R {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("zz247c-{name}"));
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    let mut files = vec![("own/own.h", OWN), ("dep/dep.h", dep), ("main.cpp", main)];
    files.extend_from_slice(extra);
    for (p, t) in files {
        let path = root.join(p);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, t).unwrap();
    }
    for (p, t) in links {
        std::os::unix::fs::symlink(t, root.join(p)).unwrap();
    }
    let mut dump = String::new();
    let (out, ok) = digest(&root, argv, &mut dump);
    let Some(out) = out else {
        return R { name: name.to_owned(), refused: false, causes: vec!["FRONT END FAILED".into()], opener: None, sites: 0, cmdline: 0, dump };
    };
    let wa1 = Cause::Unsupported("ownership/skipped-group-reads-owned-macro");
    let refused = out.causes.iter().any(|(k, c)| *k == ok && *c == wa1);
    let causes = out.causes.iter().filter(|(k, _)| *k == ok).map(|(_, c)| format!("{c:?}")).collect();
    let opener = out.skipped_group_opener.as_ref().map(|(f, line, _)| {
        let f = String::from_utf8_lossy(f);
        (f.rsplit('/').next().unwrap_or(&f).to_owned(), *line)
    });
    R { name: name.to_owned(), refused, causes, opener, sites: out.cmdline_skipped_groups.len(), cmdline: out.cmdline_once_guard_skips, dump }
}

fn show(rows: &[R]) {
    for r in rows {
        eprintln!("PROBE {:40} refused={} opener={:?} cmdline_once_guard={} cmdline_sites={} causes={:?}", r.name, r.refused, r.opener, r.cmdline, r.sites, r.causes);
    }
    for r in rows {
        eprintln!("DUMP {}\n{}", r.name, r.dump);
    }
}

#[test]
fn zz_review247c_probes() {
    let mut rows = Vec::new();
    // M: a -D read through a read-only macro chain two levels deep.
    rows.push(run("m2a_def_chain_once", &format!("#ifdef CMD_D\n#define L1 1\n#endif\n#if L1\n#define L2 1\n#endif\n{TWICE}"), &[HK, ("dep/o.h", &once_if("defined(L2)"))], HMAIN, &[b"-DCMD_D"], &[]));
    rows.push(run("m2b_expand_chain_once", &format!("#define L1 CMD_V\n#define L2 L1\n{TWICE}"), &[HK, ("dep/o.h", &once_if("L2 > 1"))], HMAIN, &[b"-DCMD_V=2"], &[]));
    rows.push(run("m2c_expand_chain_guard", &format!("#define L1 CMD_V\n#define L2 L1\n{GTWICE}"), &[HK, ("dep/g.h", &guard_if("L2 > 1"))], HMAIN, &[b"-DCMD_V=2"], &[]));
    rows.push(run("m2d_fnlike_chain_once", &format!("#define CHK(x) ((x) > 1)\n#define L2 CHK(CMD_V)\n{TWICE}"), &[HK, ("dep/o.h", &once_if("L2"))], HMAIN, &[b"-DCMD_V=2"], &[]));
    rows.push(run("m2e_def_chain_guard_value", &format!("#ifdef CMD_D\n#define L1 2\n#else\n#define L1 0\n#endif\n#define L2 L1\n{GTWICE}"), &[HK, ("dep/g.h", &guard_if("L2 > 1"))], HMAIN, &[b"-DCMD_D"], &[]));
    // N: -D deciding an #ifndef guard (or once) reached through #include_next.
    let inc2 = "#include <g.h>\n#include <g.h>\n";
    let n_argv: [&[u8]; 3] = [b"-Idep/a", b"-Idep/b", b"-DCMD_G"];
    rows.push(run("n1_include_next_guard", inc2, &[HK, ("dep/a/g.h", "#include_next <g.h>\n"), ("dep/b/g.h", &deep(&guard_if("defined(CMD_G)")))], HMAIN, &n_argv, &[]));
    let n2_argv: [&[u8]; 3] = [b"-Idep/a", b"-Idep/b", b"-DCMD_ONCE"];
    rows.push(run("n2_include_next_once", "#include <o.h>\n#include <o.h>\n", &[HK, ("dep/a/o.h", "#include_next <o.h>\n"), ("dep/b/o.h", &deep(&once_if("defined(CMD_ONCE)")))], HMAIN, &n2_argv, &[]));
    let n3_argv: [&[u8]; 3] = [b"-Idep/a", b"-Idep/b", b"-DCMD_X"];
    rows.push(run("n3_include_next_under_cmd_group", "#define PASS 2\n#include <g.h>\n", &[HK, ("dep/a/g.h", "#ifdef CMD_X\n#undef PASS\n#include_next <g.h>\n#define PASS 2\n#endif\n#include_next <g.h>\n"), ("dep/b/g.h", &deep(GP))], HMAIN, &n3_argv, &[]));
    // F: forced includes and #undef.
    rows.push(run("f1_forced_ro_undef_guard", "#include \"g.h\"\n", &[HK, ("dep/g.h", GS), ("dep/pch.h", "#include \"g.h\"\n#undef G_H\n")], HMAIN, &[b"-include", b"dep/pch.h"], &[]));
    rows.push(run("f2_forced_own_undef_guard", "#include \"g.h\"\n", &[HK, ("dep/g.h", GS), ("own/pch.h", "#include \"../dep/g.h\"\n#undef G_H\n")], HMAIN, &[b"-include", b"own/pch.h"], &[]));
    rows.push(run("f3_forced_undef_predefine_once", TWICE, &[HK, ("dep/o.h", &once_if("!defined(__STDC_HOSTED__)")), ("dep/u.h", "#undef __STDC_HOSTED__\n")], HMAIN, &[b"-include", b"dep/u.h"], &[]));
    rows.push(run("f4_forced_undef_of_cmd_def_guard", GTWICE, &[HK, ("dep/g.h", &guard_if("!defined(CMD_K)")), ("dep/u.h", "#undef CMD_K\n")], HMAIN, &[b"-DCMD_K", b"-include", b"dep/u.h"], &[]));
    rows.push(run("f5_pch_transitive_guard", "#define PASS 2\n#include \"g.h\"\n", &[HK, ("dep/g.h", GP), ("dep/pch.h", "#include \"g.h\"\n")], HMAIN, &[b"-include", b"dep/pch.h"], &[]));
    rows.push(run("f6_forced_own_undef_guard_def", GTWICE, &[HK, ("dep/g.h", &guard_if("!defined(CMD_K)")), ("own/u.h", "#undef CMD_K\n")], HMAIN, &[b"-DCMD_K", b"-include", b"own/u.h"], &[]));
    rows.push(run("f7_forced_undef_guard_reentered_then_skipped", "#define PASS 2\n#include \"g.h\"\n#include \"g.h\"\n", &[HK, ("dep/g.h", GP), ("dep/pch.h", "#include \"g.h\"\n#undef G_H\n")], HMAIN, &[b"-include", b"dep/pch.h"], &[]));
    // T: an inclusion under a taken -D group, then a skip.
    rows.push(run("t1_include_under_cmd_group_guard", "#ifdef CMD_X\n#include \"g.h\"\n#endif\n#define PASS 2\n#include \"g.h\"\n", &[HK, ("dep/g.h", GP)], HMAIN, &[b"-DCMD_X"], &[]));
    rows.push(run("t2_import_under_cmd_group", "#define PASS 1\n#ifdef CMD_X\n#import \"i.h\"\n#endif\n#undef PASS\n#define PASS 2\n#include \"i.h\"\n", &[HK, ("dep/i.h", IP)], HMAIN, &[b"-DCMD_X"], &[]));
    rows.push(run("t3_include_under_cmd_group_once", "#ifdef CMD_X\n#include \"o.h\"\n#endif\n#define PASS 2\n#include \"o.h\"\n", &[HK, ("dep/o.h", OP)], HMAIN, &[b"-DCMD_X"], &[]));
    // L: a -D that decides only through absence (a skipped #define).
    rows.push(run("l1_absence_once", &format!("#ifndef CMD_NO\n#define L1\n#endif\n{TWICE}"), &[HK, ("dep/o.h", &once_if("!defined(L1)"))], HMAIN, &[b"-DCMD_NO"], &[]));
    rows.push(run("l2_absence_guard", GTWICE, &[HK, ("dep/g.h", "#ifndef G_H\n#ifndef CMD_NO\n#define G_GATE\n#endif\n#ifndef G_GATE\n#define G_H\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n")], HMAIN, &[b"-DCMD_NO"], &[]));
    // D: refusal still first where an owned read and a -D both decide.
    rows.push(run("d1_once_owned_or_cmd", TWICE, &[X1, ("dep/o.h", &once_if("OWN_X || defined(CMD_ONCE)"))], HMAIN, &[b"-DCMD_ONCE"], &[]));
    rows.push(run("d2_guard_owned_and_cmd", GTWICE, &[X1, ("dep/g.h", &guard_if("OWN_X && defined(CMD_G)"))], HMAIN, &[b"-DCMD_G"], &[]));
    rows.push(run("d3_owned_skip_of_cmd_once", "#if defined(OWN_X)\n#include \"o.h\"\n#endif\n", &[X1, ("dep/o.h", &once_if("defined(CMD_ONCE)")), ("own/w.h", "#include \"../dep/o.h\"\n")], WMAIN, &[b"-DCMD_ONCE"], &[]));
    show(&rows);
}

/// MF probe: a command-line once/guard skip made from OWNED code ("in any
/// context"). clang 19 0 / 1 each. Mutant CountOnlyRoCtx survives the suite.
#[test]
fn zz_review247c_owned_ctx_counted() {
    let w_o = ("own/w.h", "#include \"../dep/o.h\"\n");
    let k1 = run("k1_owned_ctx_skip_of_cmd_once", "#include \"o.h\"\n", &[HK, ("dep/o.h", &once_if("defined(CMD_ONCE)")), w_o], WMAIN, &[b"-DCMD_ONCE"], &[]);
    let w_g = ("own/w.h", "#include \"../dep/g.h\"\n");
    let k2 = run("k2_owned_ctx_skip_of_cmd_guard", "#include \"g.h\"\n", &[HK, ("dep/g.h", &guard_if("defined(CMD_G)")), w_g], WMAIN, &[b"-DCMD_G"], &[]);
    show(&[]);
    eprintln!("PROBE k1 refused={} cmdline={} | k2 refused={} cmdline={}", k1.refused, k1.cmdline, k2.refused, k2.cmdline);
    assert!(!k1.refused && !k2.refused);
    assert_eq!((k1.cmdline, k2.cmdline), (1, 1), "owned-context command-line skips counted");
}
