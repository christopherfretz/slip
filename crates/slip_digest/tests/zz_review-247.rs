//! zz probes, review 247 (WP-247: once and guard skips judged in any context). Not for merge.
//! clang 19 proofs in `zz_review-247-cxx/` (`proof.py`, `cases.py`, `proofs.txt`).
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
const FMAIN: &str = "#include \"own/own.h\"\nint u(acme::T* p) { return p->v; }\n";
const OP: &str = "#pragma once\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
const IP: &str = "#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
const GP: &str = "#ifndef G_H\n#define G_H\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#endif\n";
const G2: &str = "#ifndef G_H\n#define G_H\n#ifdef PASS\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#endif\n";
const HK: (&str, &str) = ("own/hooks.h", "#define OWN_HOOK\n");
const X1: (&str, &str) = ("own/hooks.h", "#define OWN_X 1\n");

fn ev() -> String {
    "#define M 1\n#pragma push_macro(\"M\")\n#undef M\n#define M 0\nOWN_HOOK\n".to_owned()
}
fn head(c: &str, inc: &str) -> String {
    format!("#define PASS 1\n#if {c}\n#{inc}\n#endif\n#undef PASS\n#define PASS 2\n")
}
fn once_if(c: &str) -> String {
    format!("#if {c}\n#pragma once\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n")
}

struct R { name: String, refused: bool, causes: Vec<String>, opener: Option<(String, u64)>, sites: usize, dump: String }

fn run(name: &str, dep: &str, extra: &[(&str, &str)], main: &str, argv: &[&[u8]], links: &[(&str, &str)]) -> R {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("zz247-{name}"));
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    let mut files = vec![("own/own.h", OWN), ("dep/dep.h", dep), ("main.cpp", main)];
    files.extend_from_slice(extra);
    for (p, t) in files {
        std::fs::write(root.join(p), t).unwrap();
    }
    for (p, t) in links {
        std::os::unix::fs::symlink(t, root.join(p)).unwrap();
    }
    let mut dump = String::new();
    let (out, ok) = digest(&root, argv, &mut dump);
    let Some(out) = out else {
        return R { name: name.to_owned(), refused: false, causes: vec!["FRONT END FAILED".into()], opener: None, sites: 0, dump };
    };
    let wa1 = Cause::Unsupported("ownership/skipped-group-reads-owned-macro");
    let refused = out.causes.iter().any(|(k, c)| *k == ok && *c == wa1);
    let causes = out.causes.iter().filter(|(k, _)| *k == ok).map(|(_, c)| format!("{c:?}")).collect();
    let opener = out.skipped_group_opener.as_ref().map(|(f, line, _)| {
        let f = String::from_utf8_lossy(f);
        (f.rsplit('/').next().unwrap_or(&f).to_owned(), *line)
    });
    R { name: name.to_owned(), refused, causes, opener, sites: out.cmdline_skipped_groups.len(), dump }
}

fn show(rows: &[R]) {
    for r in rows {
        eprintln!("PROBE {:40} refused={} opener={:?} causes={:?} cmdline_sites={}\n{}", r.name, r.refused, r.opener, r.causes, r.sites, r.dump);
    }
}

#[test]
fn zz_review247_probes() {
    let ev = ev();
    let oif = once_if("OWN_X");
    let mut rows = Vec::new();
    let w_o = ("own/w.h", "#include \"../dep/o.h\"\n");
    let head_o = format!("{ev}{}", head("!M", "include \"o.h\""));
    // R1: two spellings
    rows.push(run("r1a_dotdot_once_infl", "#include \"o.h\"\n#include \"../dep/o.h\"\n", &[X1, ("dep/o.h", &oif)], HMAIN, &[], &[]));
    rows.push(run("r1b_symlink_once_infl", "#include \"o.h\"\n#include \"l.h\"\n", &[X1, ("dep/o.h", &oif)], HMAIN, &[], &[("dep/l.h", "o.h")]));
    let head_l = format!("{ev}{}", head("!M", "include \"l.h\""));
    rows.push(run("r1c_symlink_entry_infl_owned_skip", &head_l, &[HK, ("dep/o.h", OP), w_o], WMAIN, &[], &[("dep/l.h", "o.h")]));
    rows.push(run("r1d_symlink_dir_infl_owned_skip", &head_o, &[HK, ("dep/o.h", OP), ("own/w.h", "#include \"../dep/sub/o.h\"\n")], WMAIN, &[], &[("dep/sub", ".")]));
    rows.push(run("r1e_owned_symlink_to_ro", &head_o, &[HK, ("dep/o.h", OP), ("own/w.h", "#include \"lo.h\"\n")], WMAIN, &[], &[("own/lo.h", "../dep/o.h")]));
    let head_lg = format!("{ev}{}", head("!M", "include \"lg.h\""));
    rows.push(run("r1f_symlink_guard_infl_owned_skip", &head_lg, &[HK, ("dep/g.h", GP), ("own/w.h", "#include \"../dep/g.h\"\n")], WMAIN, &[], &[("dep/lg.h", "g.h")]));
    // R2: owned #undef of the guard
    let u = "#include \"g.h\"\n#include \"../own/u.h\"\n#define PASS 2\n#include \"g.h\"\n";
    rows.push(run("r2a_owned_undef_here", u, &[HK, ("dep/g.h", G2), ("own/u.h", "#undef G_H\n")], HMAIN, &[], &[]));
    rows.push(run("r2b_owned_undef_there", u, &[HK, ("dep/g.h", G2), ("own/u.h", "")], HMAIN, &[], &[]));
    rows.push(run("r2c_owned_undef_then_owned_include", "#include \"g.h\"\n#define PASS 2\n", &[HK, ("dep/g.h", G2), ("own/w.h", "#undef G_H\n#include \"../dep/g.h\"\n")], WMAIN, &[], &[]));
    rows.push(run("r2d_owned_undef_under_owned_if", u, &[X1, ("dep/g.h", G2), ("own/u.h", "#if OWN_X\n#undef G_H\n#endif\n")], HMAIN, &[], &[]));
    rows.push(run("r2e_owned_define_guard_first", "#define PASS 2\n#include \"g.h\"\n", &[("own/hooks.h", "#define G_H\n"), ("dep/g.h", G2)], HMAIN, &[], &[]));
    // R3: #import from a forced include
    let pre: [&[u8]; 4] = [b"-include", b"own/hooks.h", b"-include", b"dep/dep.h"];
    let f_argv = [&pre[..], &[b"-include", b"own/f.h"]].concat();
    let head_g = format!("{ev}{}", head("!M", "include \"g.h\""));
    rows.push(run("r3a_forced_import_guarded_after_infl", &head_g, &[HK, ("dep/g.h", GP), ("own/f.h", "#import \"../dep/g.h\"\n")], FMAIN, &f_argv, &[]));
    let head_i = format!("{ev}{}", head("!M", "include \"i.h\""));
    rows.push(run("r3b_forced_import_unguarded_after_infl", &head_i, &[HK, ("dep/i.h", IP), ("own/f.h", "#import \"../dep/i.h\"\n")], FMAIN, &f_argv, &[]));
    let r3c_argv: [&[u8]; 6] = [b"-include", b"own/hooks.h", b"-include", b"own/f.h", b"-include", b"dep/dep.h"];
    rows.push(run("r3c_forced_import_first_then_infl_include_ctl", "#define PASS 2\n#if !M\n#include \"i.h\"\n#endif\n", &[HK, ("dep/i.h", IP), ("own/f.h", "#define PASS 1\n#import \"../dep/i.h\"\n#undef PASS\n")], FMAIN, &r3c_argv, &[]));
    rows.push(run("r3d_forced_ro_import_owned_ifdef", "#define PASS 1\n#if OWN_X\n#import \"i.h\"\n#endif\n#undef PASS\n#define PASS 2\n#include \"i.h\"\n", &[X1, ("dep/i.h", IP)], FMAIN, &pre, &[]));
    rows.push(run("r3e_imacros_once_ctl", "#define PASS 2\n#include \"o.h\"\n", &[HK, ("dep/o.h", OP)], HMAIN, &[b"-imacros", b"dep/o.h"], &[]));
    // R4: once under __has_include
    let twice = "#include \"o.h\"\n#include \"o.h\"\n";
    rows.push(run("r4a_has_include_owned_literal", twice, &[HK, ("dep/o.h", &once_if("__has_include(\"../own/flag.h\")")), ("own/flag.h", "")], HMAIN, &[], &[]));
    rows.push(run("r4b_has_include_owned_macro", twice, &[("own/hooks.h", "#define OWN_HDR \"o.h\"\n"), ("dep/o.h", &once_if("__has_include(OWN_HDR)"))], HMAIN, &[], &[]));
    rows.push(run("r4c_has_include_ro_ctl", twice, &[HK, ("dep/o.h", &once_if("__has_include(\"o.h\")"))], HMAIN, &[], &[]));
    rows.push(run("r4d_has_include_next_owned", twice, &[HK, ("dep/o.h", &once_if("__has_include(<own_flag.h>)")), ("own/own_flag.h", "")], HMAIN, &[b"-Iown"], &[]));
    // Q4 over-refusal
    rows.push(run("o1_owned_group_then_owned_include_ctl", "#define PASS 2\n", &[X1, ("dep/g.h", GP), ("own/w.h", "#if OWN_X\n#include \"../dep/g.h\"\n#endif\n#include \"../dep/g.h\"\n")], WMAIN, &[], &[]));
    rows.push(run("o2_ro_header_twice_from_owned_ctl", "#define PASS 2\n", &[HK, ("dep/g.h", GP), ("own/w.h", "#include \"../dep/g.h\"\n#include \"../dep/g.h\"\n")], WMAIN, &[], &[]));
    let w_g = ("own/w.h", "#include \"../dep/g.h\"\n");
    rows.push(run("o3b_ro_ifdef_owned_then_owned_include", "#define PASS 2\n#ifdef OWN_X\n#include \"g.h\"\n#endif\n", &[X1, ("dep/g.h", GP), w_g], WMAIN, &[], &[]));
    let fmt = "#ifndef FMT_H\n#define FMT_H\nint fmt_f(acme::T*);\n#endif\n";
    rows.push(run("o4_feature_macro_then_owned_include", "#include \"../own/own.h\"\n#ifdef OWN_FEATURE\n#include \"fmt.h\"\n#endif\nint dep_f(acme::T*);\n", &[("own/hooks.h", "#define OWN_FEATURE\n"), ("dep/fmt.h", fmt), ("own/w.h", "#include \"../dep/fmt.h\"\n")], WMAIN, &[], &[]));
    let gcmd = "#ifndef G_H\n#ifdef CMD_G\n#define G_H\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n";
    rows.push(run("vc5_cmdline_guard_define", "#include \"g.h\"\n#include \"g.h\"\n", &[HK, ("dep/g.h", gcmd)], HMAIN, &[b"-DCMD_G"], &[]));
    rows.push(run("r5_once_in_else_branch", twice, &[X1, ("dep/o.h", "#if !OWN_X\n#else\n#pragma once\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n")], HMAIN, &[], &[]));
    rows.push(run("r2f_taken_ro_group_reads_owned", "#ifdef OWN_X\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n", &[X1], HMAIN, &[], &[]));
    // Limits: vc3 and vj/vh with the record's view
    rows.push(run("vc3_cmdline_once", twice, &[HK, ("dep/o.h", &once_if("defined(CMD_ONCE)"))], HMAIN, &[b"-DCMD_ONCE"], &[]));
    let vj = "#define ID(x) x\nID(\n#if OWN_X\n_Pragma(\"once\")\n#endif\n)\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n";
    rows.push(run("vj_once_in_macro_arg", twice, &[X1, ("dep/o.h", vj)], HMAIN, &[], &[]));
    let vh = "OWN_ONCE\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n";
    rows.push(run("vh_owned_macro_once", twice, &[("own/hooks.h", "#define OWN_ONCE _Pragma(\"once\")\n"), ("dep/o.h", vh)], HMAIN, &[], &[]));
    rows.push(run("vg_skipped_pragma", twice, &[X1, ("dep/o.h", &once_if("!OWN_X"))], HMAIN, &[], &[]));
    show(&rows);
}
