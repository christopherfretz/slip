//! zz probes, review 180p1cb (re-check b of WP-180 P1c fix round). Not for merge.
//! clang 19 proofs (here | dep): q1a 0|1, q1b 0|1, q1c(ctl) 0|0, q1d 0|0, q1e 0|1, q1f 0|1,
//! q1g 0|1, q1g2 0|1, q1h 0|1, q1i 0|1, q1k 0|1, q2a 0|0, q2b 0|1, q2c 0|1.
//! At 8b35d5a8b ACCEPTED though clang 0|1: q1e_pragma_infl, q1f_pragma_own (a `#pragma once`
//! under an influenced group), q1g_owned_ctx_once, q1g2_owned_ctx_guard (the skip in an owned
//! context). The reviewer's fix sketch (scratch fixsketch.py) refuses all four, no rules flip.
#![allow(clippy::all, clippy::pedantic, dead_code, unused)]
use std::path::Path;
use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, ReadOnlyFiles};
use slip_model::keys::RuleTable;
use slip_model::transform::Ownership;

fn wp180_disk_try_edited(
    root: &Path,
    main_rel: &str,
    extra_argv: &[&[u8]],
    edit: impl FnOnce(&mut slip_kiln::inclusions::Inclusions, &slip_kiln::kiln::source::SourceManager)
    + Send,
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
    let (_shard, res) = parse_observer_with(&obs, Phase::Verify, 1, p_opts, |unit| {
        let mut inc = unit.inclusions().expect("pp_record enabled").clone();
        edit(&mut inc, unit.sm());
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


const R180_OWN: &str = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
const R180_MAIN: &str =
    "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
const R180_HOOKS_MAIN: &str = "#include \"own/hooks.h\"\n#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
const R180_TAIL: &str =
    "#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n";

fn push(n: &str) -> String { format!("#pragma push_macro(\"{n}\")\n") }

struct R { refused: bool, causes: Vec<String>, opener: Option<(String, u64)>, incs: String }

fn whole(name: &str, dep: &str, extra: &[(&str, &str)], main: Option<&str>) -> R {
    let mut files: Vec<(&str, &str)> =
        vec![("own/own.h", R180_OWN), ("dep/dep.h", dep), ("main.cpp", main.unwrap_or(R180_MAIN))];
    files.extend_from_slice(extra);
    let root = wp180_fr3_case(&format!("zzb-{name}"), &files);
    let mut incs = String::new();
    let incs_ref = &mut incs;
    let (out, ok) = wp180_disk_try_edited(&root, "main.cpp", &[], |inc, _| {
        *incs_ref = format!("unordered={} {:?}", inc.stream.unordered,
            inc.stream.incs.iter().map(|x| (x.file.map(|f| f.index()), x.outcome, x.computed)).collect::<Vec<_>>());
    });
    let out = out.expect("parse ok");
    let wa1 = Cause::Unsupported("ownership/skipped-group-reads-owned-macro");
    let refused = out.causes.iter().any(|(k, c)| *k == ok && *c == wa1);
    let causes = out.causes.iter().filter(|(k, _)| *k == ok).map(|(_, c)| format!("{c:?}")).collect();
    let opener = out.skipped_group_opener.as_ref().map(|(f, line, _)| {
        let f = String::from_utf8_lossy(f);
        (f.rsplit('/').next().unwrap_or(&f).to_owned(), *line)
    });
    R { refused, causes, opener, incs }
}

#[test]
fn zz_review180p1cb_probes() {
    let p = push("M");
    let hm = Some(R180_HOOKS_MAIN);
    let hk = ("own/hooks.h", "#define OWN_HOOK\n");
    let op = "#pragma once\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
    let ip = "#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
    let ipg = "#ifndef I_H\n#define I_H\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#endif\n";
    let gp = "#ifndef G_H\n#define G_H\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#endif\n";
    let ev = format!("#define M 1\n{p}#undef M\n#define M 0\nOWN_HOOK\n");
    let two = |a: &str, b: &str| format!("{ev}#define PASS 1\n#if !M\n#{a}\n#endif\n#undef PASS\n#define PASS 2\n#{b}\n");
    let mut rows: Vec<(String, R)> = Vec::new();
    let mut run = |n: &str, dep: &str, extra: &[(&str, &str)], main: Option<&str>| {
        let r = whole(n, dep, extra, main);
        rows.push((n.to_owned(), r));
    };
    // Review 1's WA-1 repros
    run("g4_once_ev", &two("include \"o.h\"", "include \"o.h\""), &[hk, ("dep/o.h", op)], hm);
    run("g4_once_own", "#define PASS 1\n#if OWN_X\n#include \"o.h\"\n#endif\n#undef PASS\n#define PASS 2\n#include \"o.h\"\n",
        &[("own/hooks.h", "#define OWN_X 1\n"), ("dep/o.h", op)], hm);
    run("g4_import_ev", &two("import \"i.h\"", "import \"i.h\""), &[hk, ("dep/i.h", ip)], hm);
    // Q1 variants
    let q1a = format!("{ev}#define PASS 1\n#define HDR \"o.h\"\n#if !M\n#include HDR\n#endif\n#undef PASS\n#define PASS 2\n#include \"o.h\"\n");
    run("q1a_computed_infl", &q1a, &[hk, ("dep/o.h", op)], hm);
    run("q1b_import_guard", &two("import \"i.h\"", "import \"i.h\""), &[hk, ("dep/i.h", ipg)], hm);
    let ctl = "#define PASS 1\n#include \"o.h\"\n#undef PASS\n#define PASS 2\n#include \"o.h\"\n";
    run("q1c_sibling_tu1", &two("include \"o.h\"", "include \"o.h\""), &[hk, ("dep/o.h", op)], hm);
    run("q1c_sibling_tu2_ctl", ctl, &[hk, ("dep/o.h", op)], hm);
    let unord = "#define A 1\n#define ID(x) x\nID(\n#ifdef A\n_Pragma(\"push_macro(\\\"Q\\\")\")\n#endif\n)\n\
                 #include \"p.h\"\n#include \"p.h\"\n#ifdef Q\n#endif\nnamespace dep_ns { void k(); }\n";
    run("q1d_unord_noonce", unord, &[("dep/p.h", "extern int p_x;\n")], None);
    let once_infl = "#if !M\n#pragma once\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n";
    run("q1e_pragma_infl", &format!("{ev}#include \"o.h\"\n#include \"o.h\"\n"), &[hk, ("dep/o.h", once_infl)], hm);
    let once_own = "#if OWN_X\n#pragma once\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n";
    run("q1f_pragma_own", "#include \"o.h\"\n#include \"o.h\"\n", &[("own/hooks.h", "#define OWN_X 1\n"), ("dep/o.h", once_own)], hm);
    let wmain = "#include \"own/hooks.h\"\n#include \"own/own.h\"\n#include \"dep/dep.h\"\n#include \"own/w.h\"\nint u(acme::T* p) { return p->v; }\n";
    let head_o = format!("{ev}#define PASS 1\n#if !M\n#include \"o.h\"\n#endif\n#undef PASS\n#define PASS 2\n");
    run("q1g_owned_ctx_once", &head_o, &[hk, ("dep/o.h", op), ("own/w.h", "#include \"../dep/o.h\"\n")], Some(wmain));
    let head_g = format!("{ev}#define PASS 1\n#if !M\n#include \"g.h\"\n#endif\n#undef PASS\n#define PASS 2\n");
    run("q1g2_owned_ctx_guard", &head_g, &[hk, ("dep/g.h", gp), ("own/w.h", "#include \"../dep/g.h\"\n")], Some(wmain));
    run("q1h_path_alias", &two("include \"o.h\"", "include \"../dep/o.h\""), &[hk, ("dep/o.h", op)], hm);
    run("q1i_import_then_include", &two("import \"i.h\"", "include \"i.h\""), &[hk, ("dep/i.h", ip)], hm);
    run("q1k_else_branch", "#define PASS 1\n#if !OWN_X\n#else\n#include \"o.h\"\n#endif\n#undef PASS\n#define PASS 2\n#include \"o.h\"\n",
        &[("own/hooks.h", "#define OWN_X 1\n"), ("dep/o.h", op)], hm);
    // Q2 variants
    let tail = |h: &str| format!("{h}{R180_TAIL}");
    run("q2a_owned_line_ro_macro", &tail("#define F __FILE__\n#if __has_include(F)\n"),
        &[("own/hooks.h", "#line 1 \"nonexist.h\"\n"), ("dep/b.h", "")], hm);
    let bmain = "#include \"own/hooks.h\"\n#line 1 OWN_FILE\n#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    run("q2b_base_file_macro", &tail("#define BF __BASE_FILE__\n#if !__has_include(BF)\n"),
        &[("own/hooks.h", "#define OWN_FILE \"b.h\"\n"), ("dep/b.h", "")], Some(bmain));
    run("q2c_has_embed", &tail("#line 1 OWN_FILE\n#if __has_embed(__FILE__)\n"),
        &[("own/hooks.h", "#define OWN_FILE \"nonexist.h\"\n"), ("dep/b.h", "")], hm);
    for (n, r) in &rows {
        eprintln!("PROBE {n:28} refused={} opener={:?} causes={:?}\n      incs {}", r.refused, r.opener, r.causes, r.incs);
    }
}
