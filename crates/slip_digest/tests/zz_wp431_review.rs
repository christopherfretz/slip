//! Review probes for WP-431 (command-line skipped include targets).
//!
//! Each case is a read-only `dep/dep.h` whose group `#if !defined(SKIP_IT)`
//! is skipped under `-DSKIP_IT` and holds one skipped `#include`. A
//! dependency build without `-DSKIP_IT` enters the group. When what that
//! inclusion brings in reaches owned code, `<order>` must stay
//! indeterminate (`kiln/skipped-include-rows`), as it is for a direct
//! owned target (`wp431_command_line_skipped_include_exact`).

mod common;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use std::path::Path;

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, ReadOnlyFiles};
use slip_model::keys::RuleTable;
use slip_model::transform::Ownership;

fn case(name: &str, files: &[(&str, &str)]) -> scratch::Scratch {
    let scratch = scratch::Scratch::from_root(common::work_root, name).unwrap();
    let root = scratch.path();
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    for (path, text) in files {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), text).unwrap();
    }
    scratch
}

/// Copy of `rules.rs`'s `wp180_disk_shard_edited` at the PR head (owned
/// root, read-only `dep/`, rule `relocate acme => :: legacy`).
fn digest(root: &Path, extra_argv: &[&[u8]]) -> (slip_model::Shard, Option<Output>, slip_model::Digest) {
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
    p_opts.resolve_skipped_includes = true;
    p_opts.written = true;
    let (shard, res) = parse_observer_with(&obs, Phase::Verify, 1, p_opts, |unit| {
        let inc = unit.inclusions().expect("pp_record enabled").clone();
        let subject = |p: &[u8]| p.to_vec();
        let subj_id = |f: slip_kiln::kiln::source::FileId| {
            unit.ownership_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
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
    (shard, res, order_key)
}

const OWN: &str = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
const MAIN: &str = "#include \"own/own.h\"\n#include \"dep/dep.h\"\n";

fn order_cause(root: &Path, args: &[&[u8]]) -> Option<Cause> {
    let (_, out, order) = digest(root, args);
    let out = out.expect("ok parse");
    out.causes.iter().find(|(k, _)| *k == order).map(|(_, c)| *c)
}

const III: Option<Cause> = Some(Cause::Unsupported("kiln/skipped-include-rows"));

/// Control: the PR's own read-only leaf target is determinate, and a
/// direct owned target is indeterminate.
#[test]
fn zz_wp431_controls() {
    for (name, inc, want) in [
        ("zz-wp431-leaf", "#include \"leaf.h\"\n", None),
        ("zz-wp431-owned", "#include \"../own/unentered.h\"\n", III),
    ] {
        let dep = format!("#if !defined(SKIP_IT)\n{inc}#endif\n");
        let root = case(
            name,
            &[
                ("own/own.h", OWN),
                ("own/unentered.h", "namespace acme { void moved(); }\n"),
                ("dep/leaf.h", "void leaf();\n"),
                ("dep/dep.h", &dep),
                ("main.cpp", MAIN),
            ],
        );
        assert_eq!(order_cause(&root, &[b"-DSKIP_IT"]), want, "{name}");
    }
}

/// WA probe: the skipped target is a read-only wrapper the observer never
/// opened, and the wrapper includes an owned header. The dependency build
/// that enters the group brings in owned code exactly as for a direct
/// owned target, but no recorded inclusion leaves the unopened wrapper, so
/// it is not "ordering-relevant" and the group is answered determinate.
#[test]
fn zz_wp431_unopened_read_only_wrapper_of_owned_header() {
    let root = case(
        "zz-wp431-wrapper",
        &[
            ("own/own.h", OWN),
            ("own/unentered.h", "namespace acme { void moved(); }\n"),
            ("dep/wrap.h", "#include \"../own/unentered.h\"\n"),
            ("dep/dep.h", "#if !defined(SKIP_IT)\n#include \"wrap.h\"\n#endif\n"),
            ("main.cpp", MAIN),
        ],
    );
    assert_eq!(order_cause(&root, &[b"-DSKIP_IT"]), III, "unopened wrapper -> owned");
}

/// Same, with the wrapper reaching the owned header through a second
/// unopened read-only header.
#[test]
fn zz_wp431_unopened_wrapper_chain_of_owned_header() {
    let root = case(
        "zz-wp431-wrapper-chain",
        &[
            ("own/own.h", OWN),
            ("own/unentered.h", "namespace acme { void moved(); }\n"),
            ("dep/mid.h", "#include \"../own/unentered.h\"\n"),
            ("dep/wrap.h", "#include \"mid.h\"\n"),
            ("dep/dep.h", "#if !defined(SKIP_IT)\n#include \"wrap.h\"\n#endif\n"),
            ("main.cpp", MAIN),
        ],
    );
    assert_eq!(order_cause(&root, &[b"-DSKIP_IT"]), III, "unopened wrapper chain -> owned");
}

/// A read-only spelling that is a symlink to an owned header.
#[test]
fn zz_wp431_symlink_to_owned_header() {
    let root = case(
        "zz-wp431-symlink",
        &[
            ("own/own.h", OWN),
            ("own/unentered.h", "namespace acme { void moved(); }\n"),
            ("dep/dep.h", "#if !defined(SKIP_IT)\n#include \"link.h\"\n#endif\n"),
            ("main.cpp", MAIN),
        ],
    );
    std::os::unix::fs::symlink("../own/unentered.h", root.join("dep/link.h")).unwrap();
    assert_eq!(order_cause(&root, &[b"-DSKIP_IT"]), III, "symlink -> owned");
}

/// A read-only directory spelling that is a symlink to the owned tree.
#[test]
fn zz_wp431_symlinked_directory_to_owned() {
    let root = case(
        "zz-wp431-symlink-dir",
        &[
            ("own/own.h", OWN),
            ("own/unentered.h", "namespace acme { void moved(); }\n"),
            ("dep/dep.h", "#if !defined(SKIP_IT)\n#include \"sub/unentered.h\"\n#endif\n"),
            ("main.cpp", MAIN),
        ],
    );
    std::os::unix::fs::symlink("../own", root.join("dep/sub")).unwrap();
    assert_eq!(order_cause(&root, &[b"-DSKIP_IT"]), III, "dir symlink -> owned");
}

/// A skipped `#include_next` whose next match is owned.
#[test]
fn zz_wp431_include_next_to_owned() {
    let root = case(
        "zz-wp431-include-next",
        &[
            ("own/own.h", OWN),
            ("own/inc/n.h", "namespace acme { void moved(); }\n"),
            ("dep/inc/n.h", "#if !defined(SKIP_IT)\n#include_next <n.h>\n#endif\n"),
            ("dep/dep.h", "#include <n.h>\n"),
            ("main.cpp", MAIN),
        ],
    );
    assert_eq!(
        order_cause(&root, &[b"-DSKIP_IT", b"-Idep/inc", b"-Iown/inc"]),
        III,
        "include_next -> owned"
    );
}
