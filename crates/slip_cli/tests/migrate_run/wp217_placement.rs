//! `spec/migrate.md` §9.2. The placement allowlist closes over the database, including commands that
//! never see the edited file. A waived conditional arm must also close across all readers.
use std::path::Path;

use slip_model::Shard;
use slip_model::overlay::HeadMember;

use super::{
    Access, BasisRoot, Digest, Object, Overlay, Phase, Store, Value, fs, get_field, get_str, json,
    oracle, os, run_slip_env, test_root,
};

#[test]
fn placement_a5_requires_neutrality_in_every_command() {
    let root = test_root("placement-a5");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let source = src.join("edit.cpp");
    let other = src.join("other.cpp");
    let policy = root.join("policy");
    let db = root.join("compile_commands.json");
    fs::write(
        &source,
        "#ifndef UINT64_MAX\n#define UINT64_MAX 0xffffffffffffffffULL\n#endif\n\
         unsigned long long capacity = UINT64_MAX;\n\
         namespace legacy {\nint move() { return 1; }\nnamespace {\n\
         int stay() { return 2; }\nint other() { return 3; }\n}\n}\n\
         int main() { return legacy::move() + legacy::stay() + legacy::other() - 6; }\n",
    )
    .unwrap();
    fs::write(
        &other,
        "#define WP217_READ_ON_REPEAT\n#include \"repeat.h\"\n#undef WP217_READ_ON_REPEAT\n\
         #include \"repeat.h\"\n\
         #ifdef WP217_READ_CONFIG\n#include \"external-config.h\"\n#endif\nint unrelated();\n",
    )
    .unwrap();
    // The same literal include is live in one entry and skipped in another.
    // Its resolved target was already read, so it needs no A6 waiver.
    fs::write(
        src.join("repeat.h"),
        "#ifdef WP217_READ_ON_REPEAT\n#include \"neutral.h\"\n#endif\n",
    )
    .unwrap();
    fs::write(src.join("neutral.h"), "#define WP217_UNUSED 1\n").unwrap();
    fs::write(src.join("external-config.h"), "#undef UINT64_MAX\n#define UINT64_MAX namespace\n")
        .unwrap();
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\n").unwrap();

    for (label, closed, requested, only, definition, expected) in [
        ("allowed", true, true, false, "-DUINT64_MAX=99", true),
        ("foreign-definition", true, true, false, "-DUINT64_MAX=namespace", false),
        ("active-include", true, true, false, "-DUINT64_MAX=99", false),
        ("open", false, true, false, "-DUINT64_MAX=99", false),
        ("partial", true, true, true, "-DUINT64_MAX=99", false),
        ("default-off", true, false, false, "-DUINT64_MAX=99", false),
    ] {
        let commands =
            [(source.as_path(), None), (other.as_path(), Some(definition))].into_iter().chain(
                (label == "active-include")
                    .then_some((other.as_path(), Some("-DWP217_READ_CONFIG"))),
            );
        write_commands(&src, &db, commands);

        let store = root.join(format!("{label}-store"));
        let summary = root.join(format!("{label}-summary.json"));
        let patch = root.join(format!("{label}.patch"));
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        let owned = if only { source.as_path() } else { src.as_path() };
        for (flag, path) in [
            ("--db", db.as_path()),
            ("--owned", owned),
            ("--policy", policy.as_path()),
            ("--store", store.as_path()),
            ("--summary", summary.as_path()),
            ("--patch", patch.as_path()),
        ] {
            args.extend([flag.into(), path.as_os_str().to_owned()]);
        }
        if closed {
            args.push("--closed-world".into());
        }
        if requested {
            args.push("--placement-assumptions".into());
        }
        if only {
            args.extend(os(&["--only", "edit.cpp"]));
        }
        let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
        assert_eq!(status, 0, "{label}: {stdout}\n{stderr}");
        let report = json::parse(&fs::read(summary).unwrap()).unwrap();
        let assumptions = get_field(&report, "assumptions").unwrap();
        let a5 = get_field(assumptions, "a5").unwrap();
        assert_eq!(get_field(a5, "enabled"), Some(&Value::Bool(closed && requested && !only)));
        let Some(Value::Array(allowed)) = get_field(a5, "allowed") else {
            panic!("{label}: {a5:?}");
        };
        let name = Value::Str("UINT64_MAX".to_owned());
        assert_eq!(allowed.contains(&name), expected, "{label}: {a5:?}");
        if matches!(label, "foreign-definition" | "active-include") {
            let Some(Value::Array(refused)) = get_field(a5, "refused") else {
                panic!("{a5:?}");
            };
            assert!(refused.iter().any(|row| get_str(row, "name") == Some("UINT64_MAX")
                && get_str(row, "reason").unwrap().starts_with("non-neutral:")));
        }
        assert_skipped_include_waivers(assumptions, label, expected);
        // `edit.cpp` is the only command that reads its cuts, so Kiln's
        // observed-unit scope (A8) closes them on that command alone, A5
        // refusal or not: the non-neutral definitions are other commands'.
        let observed = closed && requested && !only;
        let patch = fs::read_to_string(patch).unwrap_or_default();
        assert_eq!(patch.contains("acme::move()"), expected || observed, "{label}: {patch}");
        // The anonymous run requires a second certificate from RequalSession.
        assert_eq!(
            patch.contains("namespace legacy { namespace {"),
            expected || observed,
            "{label}: {patch}"
        );
    }
}

fn assert_skipped_include_waivers(assumptions: &Value, label: &str, expected: bool) {
    let a6 = get_field(assumptions, "a6").unwrap();
    let waivers = get_field(a6, "macro_neutrality").unwrap().as_array().unwrap();
    let waived_include = waivers.iter().any(|row| {
        get_str(row, "name") == Some("UINT64_MAX")
            && get_field(row, "waived_sites").unwrap().as_array().unwrap().iter().any(|site| {
                get_str(site, "kind") == Some("skipped_include")
                    && get_str(site, "file").is_some_and(|file| file.ends_with("other.cpp"))
                    && get_str(site, "condition_text")
                        .is_some_and(|text| text.contains("external-config.h"))
                    && get_str(site, "observer").is_some()
            })
    });
    assert_eq!(waived_include, expected, "{label}: {a6:?}");
    assert!(
        waivers.iter().all(|row| {
            get_field(row, "waived_sites").unwrap().as_array().unwrap().iter().all(|site| {
                get_str(site, "condition_text").is_none_or(|text| !text.contains("neutral.h"))
            })
        }),
        "{label}: the reread does not need an include waiver: {a6:?}",
    );
}

#[test]
fn placement_a6_refuses_an_arm_read_by_a_command_that_refuses_the_cut() {
    assert_a6_arm_closure(true, true, false, "");
}

#[test]
fn placement_a6_closes_an_arm_read_by_no_command() {
    assert_a6_arm_closure(false, true, true, "");
    assert_a6_arm_closure(false, false, false, "");
}

#[test]
fn placement_a6_rechecks_the_qualified_member_facts() {
    // Unlike an ordinary member cut, the envelope around a conditional is itself
    // a survey fact. The closed A6 waiver exposes that envelope to the fold.
    let conditional = "#if 1\ninline int together() { return 4; }\n\
        inline int guarded() { return 5; }\n#endif\ninline int later_hold() { return 6; }\n";
    assert_a6_arm_closure(false, true, true, conditional);
}

const A7_REST: &str = "namespace legacy {\nint move() { return 1; }\nnamespace {\n\
                       int stay() { return 2; }\nint other() { return 3; }\n}\n}\n\
                       int main() { return legacy::move() + legacy::stay() + legacy::other() - 6; }\n";

/// What one [`a7_run`] published: the summary, the patch, the overlay's head
/// obligations (each the spellings of its members) and the store's first
/// `pins-explain` (empty when the first round pinned nothing).
struct A7Run {
    report: Value,
    patch: String,
    heads: Vec<Vec<String>>,
    pins: String,
}

/// One closed-world run of `edit.cpp` (`source`) and `other.cpp` (`other`,
/// compiled with `flag`) with `--placement-assumptions`, and A7 when `a7`.
/// Every configuration must compile on the published image.
fn a7_run(label: &str, files: &[(&str, &str)], flag: Option<&str>, a7: bool) -> A7Run {
    let root = test_root(&format!("placement-a7-{label}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let source = src.join("edit.cpp");
    let other = src.join("other.cpp");
    let db = root.join("compile_commands.json");
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\n").unwrap();
    write_commands(&src, &db, [(source.as_path(), None), (other.as_path(), flag)]);
    let store = root.join("store");
    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let vfs = root.join("vfs.json");
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--closed-world",
        "--placement-assumptions",
    ]);
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", src.as_path()),
        ("--policy", policy.as_path()),
        ("--store", store.as_path()),
        ("--summary", summary.as_path()),
        ("--patch", patch.as_path()),
        ("--vfs", vfs.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    if a7 {
        args.push("--placement-paste-products".into());
    }
    let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(status, 0, "{label}: {stdout}\n{stderr}");
    let report = json::parse(&fs::read(summary).unwrap()).unwrap();
    let patch = fs::read_to_string(patch).unwrap_or_default();
    // Whatever moved, every configuration compiles on the image.
    for (file, flag) in [(&source, None), (&other, flag)] {
        let mut clang = oracle::oracle().compile();
        clang.args(["-std=c++17", "-fsyntax-only"]).args(flag);
        if vfs.is_file() {
            clang.arg("-ivfsoverlay").arg(&vfs);
        }
        let out = clang.arg(file).output().unwrap();
        assert!(out.status.success(), "{label}: {}", String::from_utf8_lossy(&out.stderr));
    }
    let heads = get_str(&report, "overlay").map_or_else(Vec::new, |id| {
        let id = Digest::from_hex(id).unwrap();
        let from = Store::open(&store, Access::Shared).unwrap();
        let bytes = from.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        let spelled = |m: &HeadMember| String::from_utf8(m.ident.clone()).unwrap();
        overlay.heads.iter().map(|h| h.members.iter().map(spelled).collect()).collect()
    });
    let pins = fs::read_to_string(store.join("pins-explain.1")).unwrap_or_default();
    A7Run { report, patch, heads, pins }
}

/// Whether some round's published edit relied on Kiln's A7 answer.
fn used_a7(report: &Value) -> bool {
    get_field(report, "rounds").unwrap().as_array().unwrap().iter().any(|round| {
        get_field(round, "placement_assumptions")
            .is_some_and(|used| get_field(used, "A7-paste-products").is_some())
    })
}

/// WP-224, A7 end to end. The pasted name `WP224_FATAL` is Kiln's A7
/// receipt for the cuts of `edit.cpp`. It is allowed only when Kiln's
/// `macro_name_status` answers `Absent` in every command, including
/// `other.cpp`, which never enters `edit.cpp`: then an edit is published
/// on Kiln's A7 answer and every configuration compiles on the image. One
/// command that defines the name, on its command line or in its text,
/// refuses it for the whole database. Without the opt-in the summary has no
/// `a7` section and nothing relies on A7.
#[test]
fn placement_a7_requires_paste_product_absence_in_every_command() {
    let edit = format!(
        "#ifndef WP224_PASTE\n#define WP224_PASTE(x) WP224_##x\n#endif\n\
         int WP224_PASTE(FATAL);\n{A7_REST}"
    );
    let product = "WP224_FATAL";
    for (label, a7, flag, defines, allowed) in [
        ("absent", true, None, false, true),
        ("command-line", true, Some("-DWP224_FATAL=17"), false, false),
        ("defining-command", true, None, true, false),
        ("off", false, None, false, false),
    ] {
        let other = if defines {
            "#define WP224_FATAL 1\nint unrelated();\n"
        } else {
            "int unrelated();\n"
        };
        let A7Run { report, patch, .. } =
            a7_run(label, &[("edit.cpp", &edit), ("other.cpp", other)], flag, a7);
        assert_eq!(used_a7(&report), allowed, "{label}: {}", json::write_pretty(&report).unwrap());
        if allowed {
            assert!(patch.contains("acme::move()"), "{label}: {patch}");
            assert!(patch.contains("namespace legacy { namespace {"), "{label}: {patch}");
        }
        let assumptions = get_field(&report, "assumptions").unwrap();
        let Some(a7_report) = get_field(assumptions, "a7") else {
            assert!(!a7, "{label}: {assumptions:?}");
            continue;
        };
        assert!(a7, "{label}: A7 off writes no a7 section: {a7_report:?}");
        let rows = |key| get_field(a7_report, key).unwrap().as_array().unwrap();
        assert_eq!(get_field(a7_report, "enabled"), Some(&Value::Bool(true)));
        let receipt = rows("discovered").iter().find(|row| get_str(row, "name") == Some(product));
        let receipt = receipt.unwrap_or_else(|| panic!("{label}: {a7_report:?}"));
        assert_eq!(get_field(receipt, "observers").unwrap().as_array().unwrap().len(), 1);
        assert_eq!(rows("allowed").contains(&Value::Str(product.to_owned())), allowed);
        let veto = rows("refused").iter().find(|row| get_str(row, "name") == Some(product));
        assert_eq!(veto.is_some(), !allowed, "{label}: {a7_report:?}");
        if let Some(veto) = veto {
            let reason = get_str(veto, "reason").unwrap();
            let kind = if defines { "Defined" } else { "CommandLine" };
            assert!(reason.starts_with("present:") && reason.contains(kind), "{label}: {reason}");
        }
    }
}

/// WP-224 review F2. A command whose only relation to the product is a
/// conditional test that can FORM it by a paste gets Kiln's `Unknown`
/// answer (`DerivedTest`), not `Absent` and not `Present`. Only `Absent`
/// in every command allows a product, so the `Unknown` answer vetoes it for
/// the whole database just as a defining command does: the product is not
/// allowed, its refused row carries Kiln's `unknown:` answer, and no round
/// relies on A7.
#[test]
fn placement_a7_unknown_answer_in_another_command_vetoes_the_product() {
    let edit = format!(
        "#ifndef WP224_PASTE\n#define WP224_PASTE(x) WP224_##x\n#endif\n\
         int WP224_PASTE(FATAL);\n{A7_REST}"
    );
    let other = "#define WP224_ON(x) defined(WP224_##x)\n#if WP224_ON(FATAL)\n\
                 int configured();\n#endif\nint unrelated();\n";
    let product = "WP224_FATAL";
    let A7Run { report, .. } =
        a7_run("derived-test", &[("edit.cpp", &edit), ("other.cpp", other)], None, true);
    let a7 = get_field(get_field(&report, "assumptions").unwrap(), "a7").unwrap();
    let rows = |key| get_field(a7, key).unwrap().as_array().unwrap();
    assert!(!rows("allowed").contains(&Value::Str(product.to_owned())), "{a7:?}");
    let veto = rows("refused").iter().find(|row| get_str(row, "name") == Some(product));
    let veto = veto.unwrap_or_else(|| panic!("no veto row: {a7:?}"));
    let reason = get_str(veto, "reason").unwrap();
    assert!(reason.starts_with("unknown:"), "expected Kiln's Unknown answer: {reason}");
    assert!(!used_a7(&report), "{a7:?}");
}

/// A paste made inside an inner macro that the invoked macro's replacement
/// list calls (the gtest shape, `TEST` -> `GTEST_TEST_` ->
/// `GTEST_TEST_CLASS_NAME_(a, b)` = `a##_##b##_Test`). Since Kiln WP-5434 the
/// nested paste gets an A7 receipt, which names the forwarded identifier
/// too: `{Paste, Paste_Test}`. Both are absent in every command, so both
/// are allowed, an edit is published on Kiln's A7 answer, and every
/// configuration compiles on the image. No receipt name names a mover.
#[test]
fn placement_a7_nested_paste_receipt_is_closed_and_used() {
    let (A7Run { report, patch, .. }, a7) = nested_test_run("nested", "Paste");
    let names = |key| get_field(&a7, key).unwrap().as_array().unwrap().to_vec();
    let discovered: Vec<_> =
        names("discovered").iter().filter_map(|r| get_str(r, "name")).map(str::to_owned).collect();
    assert_eq!(discovered, ["Paste", "Paste_Test"], "{a7:?}");
    assert_eq!(names("allowed"), [Value::Str("Paste".into()), Value::Str("Paste_Test".into())]);
    assert_eq!(names("refused"), [], "{a7:?}");
    assert!(used_a7(&report), "{}", json::write_pretty(&report).unwrap());
    assert!(patch.contains("acme::move()"), "{patch}");
    let first = &rounds(&report)[0];
    assert!(get_field(first, "block_refusals").is_none_or(|r| r.as_object().unwrap().is_empty()));
    assert_gate_verified("nested", &report);
}

/// The client's half of Kiln's receipt contract (WP-5434): Kiln does not
/// match receipt names against the move plan, so Slip does. Here the
/// forwarded identifier of the nested paste is `move`, the name of the mover
/// `legacy::move`: the receipt `{move, move_Test}` names it, so round one
/// refuses `pasted` at its root opening and pins it (no macro row refuses
/// anything: the product `move_Test` is a declaration). Round two keeps
/// `legacy::move` in `legacy`, moves the rest, and the gate verifies the
/// image. No published round moves `legacy::move`.
#[test]
fn placement_a7_receipt_naming_a_mover_keeps_it() {
    let (run, a7) = nested_test_run("receipt-mover", "move");
    let report = &run.report;
    let discovered: Vec<_> = get_field(&a7, "discovered")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| get_str(r, "name"))
        .collect();
    assert_eq!(discovered, ["move", "move_Test"], "{a7:?}");
    assert!(used_a7(report), "{}", json::write_pretty(report).unwrap());
    let first = &rounds(report)[0];
    let refused = get_field(first, "block_refusals").unwrap().as_object().unwrap();
    assert_eq!(refused.len(), 1, "{first:?}");
    assert_eq!(refused[0].0, "pasted", "{first:?}");
    let site = run.pins.lines().find(|l| l.starts_with("site\tsite_refused\tpasted\t"));
    let site = site.unwrap_or_else(|| panic!("{}", run.pins));
    assert!(site.contains("\tlegacy::move()\t"), "{site}");
    // `legacy::move` is kept in `legacy`; the rest moved.
    assert!(!run.patch.contains("acme::move()"), "{}", run.patch);
    assert!(run.patch.contains("acme::other()"), "{}", run.patch);
    assert_gate_verified("receipt-mover", report);
}

/// The receipt check (as `placement_a7_receipt_naming_a_mover_keeps_it`)
/// reaches past a unit's own name: a receipt name that names a member of a
/// moved class keeps the class, and one that names a namespace under
/// `--from` keeps every mover under it. Each is the only refusal of round
/// one; round two keeps the named mover in `legacy`, moves `other`, and the
/// gate verifies the image.
#[test]
fn placement_a7_receipt_naming_a_member_or_namespace_keeps_its_movers() {
    let rest = "namespace legacy {\nstruct Box { int get() { return 1; } };\n\
                namespace inner { int f() { return 2; } }\nnamespace {\n\
                int stay() { return 2; }\nint other() { return 3; }\n}\n}\n\
                int main() { return legacy::Box().get() + legacy::inner::f() + legacy::stay() \
                + legacy::other() - 8; }\n";
    for (name, kept, moved) in
        [("get", "legacy::Box", "acme::inner::f()"), ("inner", "legacy::inner::f()", "acme::Box()")]
    {
        let (run, a7) = nested_test_run_with(&format!("receipt-{name}"), name, rest);
        let report = &run.report;
        let discovered: Vec<_> = get_field(&a7, "discovered")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| get_str(r, "name"))
            .collect();
        assert_eq!(discovered, [name.to_owned(), format!("{name}_Test")], "{a7:?}");
        let first = &rounds(report)[0];
        let refused = get_field(first, "block_refusals").unwrap().as_object().unwrap();
        let refused: Vec<&str> = refused.iter().map(|(reason, _)| reason.as_str()).collect();
        assert_eq!(refused, ["pasted"], "{name}: {first:?}");
        let site = run.pins.lines().find(|l| l.starts_with("site\tsite_refused\tpasted\t"));
        let site = site.unwrap_or_else(|| panic!("{name}: {}", run.pins));
        assert!(site.contains(&format!("\t{kept}\t")), "{name}: {site}");
        assert!(run.patch.contains("acme::other()"), "{name}: {}", run.patch);
        assert!(run.patch.contains(moved), "{name}: {}", run.patch);
        assert_gate_verified(name, report);
    }
}

/// One [`a7_run`] of the gtest shape (a nested paste forwarding `name`)
/// before [`A7_REST`], A7 on, and its `a7` report section.
fn nested_test_run(label: &str, name: &str) -> (A7Run, Value) {
    nested_test_run_with(label, name, A7_REST)
}

/// [`nested_test_run`] with `rest` after the invocation.
fn nested_test_run_with(label: &str, name: &str, rest: &str) -> (A7Run, Value) {
    let header = "#ifndef WP224_GTEST_H\n#define WP224_GTEST_H\n#define WP224_CN(s) s##_Test\n\
                  #define WP224_TEST(s) int WP224_CN(s)\n#endif\n";
    let edit = format!("#include \"gtest.h\"\nWP224_TEST({name});\n{rest}");
    let run = a7_run(
        label,
        &[("gtest.h", header), ("edit.cpp", &edit), ("other.cpp", "int unrelated();\n")],
        None,
        true,
    );
    let a7 = get_field(get_field(&run.report, "assumptions").unwrap(), "a7").unwrap().clone();
    (run, a7)
}

/// `legacy::move`, which moves, in an owned header that `edit.cpp` includes.
const PASTE_LEGACY_H: &str = "#ifndef LEGACY_H\n#define LEGACY_H\nnamespace legacy {\ninline int move() { return 1; }\n}\n#endif\n";

/// The use of a paste product and the cut of [`A7_REST`]'s shape after it.
const PASTE_USE: &str = "int call() { return CALL(mo); }\nnamespace legacy {\nnamespace {\n\
                         int stay() { return 2; }\nint other() { return 3; }\n}\n}\n\
                         int main() { return call() + legacy::stay() + legacy::other() - 6; }\n";

/// One [`a7_run`] of a paste product `legacy::move` formed by `macros`
/// (written in `edit.cpp`, or in the owned `macros.h` when `in_header`), the
/// use `CALL(mo)` in `edit.cpp`, and its invocation's `line@lo-hi` in Kiln's
/// hazard records.
fn paste_run(label: &str, macros: &str, in_header: bool, a7: bool) -> (A7Run, String) {
    let header = format!("#ifndef MACROS_H\n#define MACROS_H\n{macros}#endif\n");
    let head = if in_header { "#include \"macros.h\"\n" } else { macros };
    let edit = format!("#include \"legacy.h\"\n{head}{PASTE_USE}");
    let lo = edit.find("CALL(mo)").unwrap();
    let at = format!("edit.cpp:{}@{lo}-{}", edit[..lo].matches('\n').count() + 1, lo + 4);
    let mut files = vec![
        ("legacy.h", PASTE_LEGACY_H),
        ("edit.cpp", edit.as_str()),
        ("other.cpp", "int unrelated();\n"),
    ];
    if in_header {
        files.push(("macros.h", header.as_str()));
    }
    (a7_run(label, &files, None, a7), at)
}

/// The rounds of a run's summary.
fn rounds(report: &Value) -> &[Value] {
    get_field(report, "rounds").unwrap().as_array().unwrap()
}

/// The last round published an image that Slip's own publication gate
/// checked (`slip verify` of the image) and that no reader rejected.
fn assert_gate_verified(label: &str, report: &Value) {
    let last = rounds(report).last().unwrap();
    assert_eq!(get_str(last, "edit_set_state"), Some("accepted"), "{label}: {last:?}");
    let gate = get_field(last, "publication").unwrap_or_else(|| panic!("{label}: {last:?}"));
    assert_eq!(get_field(gate, "checked"), Some(&Value::Bool(true)), "{label}: {gate:?}");
    assert_eq!(get_field(gate, "rejected").unwrap().as_array().unwrap(), &[], "{label}: {gate:?}");
    assert_eq!(get_str(report, "stop_reason"), Some("refusal_free"), "{label}");
}

/// No round relied on a placement assumption beyond A8, and the run's A7
/// section, when requested, discovered no paste product.
fn assert_no_a7_receipt(label: &str, report: &Value, a7: bool) {
    assert!(!used_a7(report), "{label}");
    let assumptions = get_field(report, "assumptions").unwrap();
    match get_field(assumptions, "a7") {
        Some(section) => {
            assert!(a7, "{label}: A7 off writes no a7 section: {section:?}");
            let discovered = get_field(section, "discovered").unwrap().as_array().unwrap();
            assert_eq!(discovered, &[], "{label}: {section:?}");
        }
        None => assert!(!a7, "{label}: {assumptions:?}"),
    }
}

/// The paste-product contract (WP-224): an A7 receipt lists every name a
/// paste can form, a superset, and Kiln checks none of them against the move
/// plan (WP-5434): Slip does. Nested paste: `CALL(mo)` forms `legacy::move`
/// with `CN(s) s##ve` inside `CALL`'s `legacy::CN(s)()`. The whole name has
/// no single replacement-list range (Kiln's written range of `move` is made
/// by `##`), so the row is class X (`Classifier::body_site` gives no site)
/// and requalification refuses it `macro_body` at the `CALL` invocation
/// (`x_arm`: the leader `legacy` is replacement-list text). With A7, Kiln
/// gives the cut the receipt `{mo, move}` (WP-5434), and `move` names the
/// mover: the plan also refuses `pasted` at its root opening. Both pin
/// `legacy::move()` in round one, round two keeps it in `legacy` and moves
/// the rest, and the publication gate verifies the image: `call()` still
/// resolves. Without A7 there is no receipt: Kiln's `R2UnstableMacro`
/// `UnknownText` at the invocation is waived by A8 on `edit.cpp`, and the
/// `macro_body` refusal alone keeps the mover. Same with the macros in a
/// header.
#[test]
fn placement_nested_paste_product_of_a_mover_is_refused_and_kept() {
    let macros = "#define CN(s) s##ve\n#define CALL(s) legacy::CN(s)()\n";
    for (label, in_header, a7) in
        [("nested-off", false, false), ("nested-on", false, true), ("nested-header", true, true)]
    {
        let (run, at) = paste_run(label, macros, in_header, a7);
        let report = &run.report;
        let first = &rounds(report)[0];
        let refused = get_field(first, "block_refusals").unwrap().as_object().unwrap();
        let refused: Vec<&str> = refused.iter().map(|(reason, _)| reason.as_str()).collect();
        if a7 {
            let section = get_field(get_field(report, "assumptions").unwrap(), "a7").unwrap();
            let discovered = get_field(section, "discovered").unwrap().as_array().unwrap();
            let discovered: Vec<_> = discovered.iter().filter_map(|r| get_str(r, "name")).collect();
            assert_eq!(discovered, ["mo", "move"], "{label}: {section:?}");
            assert!(used_a7(report), "{label}");
            assert_eq!(refused, ["macro_body", "pasted"], "{label}: {first:?}");
            let site = run.pins.lines().find(|l| l.starts_with("site\tsite_refused\tpasted\t"));
            let site = site.unwrap_or_else(|| panic!("{label}: {}", run.pins));
            assert!(site.contains("\tlegacy::move()\t"), "{label}: {site}");
        } else {
            assert_no_a7_receipt(label, report, a7);
            let hazards = get_field(get_field(report, "assumptions").unwrap(), "a8").unwrap();
            let hazards = get_field(hazards, "hazards").unwrap().as_array().unwrap();
            assert!(
                hazards.iter().any(|row| get_str(row, "record").is_some_and(|r| {
                    r.starts_with("R2UnstableMacro UnknownText ") && r.contains(&at)
                })),
                "{label}: {at}: {hazards:?}"
            );
            assert_eq!(refused, ["macro_body"], "{label}: {first:?}");
        }
        // `macro_held` counts the movers only a macro refusal pins.
        let held = u64::from(!a7);
        assert_eq!(get_field(report, "macro_held").and_then(Value::as_u64), Some(held), "{label}");
        let site = run.pins.lines().find(|l| l.starts_with("site\tsite_refused\tmacro_body\t"));
        let site = site.unwrap_or_else(|| panic!("{label}: {}", run.pins));
        assert!(site.contains("\tlegacy::move()\t") && site.contains("\tmacro=true"), "{site}");
        assert!(run.pins.lines().any(|l| l.starts_with("macro\tCALL\t")), "{}", run.pins);
        // `legacy::move` is kept and nothing in the macros changed; the rest moved.
        let edited = |file| run.patch.contains(&format!("/{file}\n"));
        assert!(!edited("legacy.h") && !edited("macros.h"), "{label}: {}", run.patch);
        let changed = |l: &&str| l.starts_with(['+', '-']) && l.contains("CALL(s)");
        assert!(!run.patch.lines().any(|l| changed(&l)), "{label}: {}", run.patch);
        assert!(run.patch.contains("acme::other()"), "{label}: {}", run.patch);
        assert!(run.heads.is_empty(), "{label}: {:?}", run.heads);
        assert_gate_verified(label, report);
    }
}

/// The paste-product contract (see
/// `placement_nested_paste_product_of_a_mover_is_refused_and_kept`), direct
/// paste: `CALL(s) legacy::s##ve()` forms `legacy::move` in its own list.
/// No placement assumption and no A7 receipt, A7 on or off. The qualifier is
/// a WP-387 head site: requalification respells it `::acme::` and leaves the
/// paste, and the overlay's head obligation names the product `move`, which
/// the publication gate's verify holds on the image (`call()` resolves to
/// `acme::move`). Same with the macro in a header.
#[test]
fn placement_direct_paste_product_of_a_mover_is_a_verified_head() {
    let macros = "#define CALL(s) legacy::s##ve()\n";
    for (label, in_header, a7) in
        [("direct-off", false, false), ("direct-on", false, true), ("direct-header", true, true)]
    {
        let (run, _) = paste_run(label, macros, in_header, a7);
        let report = &run.report;
        assert_no_a7_receipt(label, report, a7);
        assert!(
            rounds(report).iter().all(|round| get_field(round, "placement_assumptions")
                .and_then(Value::as_object)
                .is_none_or(<[_]>::is_empty)),
            "{label}: {}",
            json::write_pretty(report).unwrap()
        );
        assert!(run.patch.contains("+#define CALL(s) ::acme::s##ve()\n"), "{label}: {}", run.patch);
        assert!(run.patch.contains("/legacy.h\n"), "{label}: {}", run.patch);
        assert!(run.patch.contains("-namespace legacy {\n+namespace acme {\n inline int move()"));
        assert_eq!(run.heads, [["move"]], "{label}");
        assert!(run.pins.is_empty(), "{label}: {}", run.pins);
        assert_gate_verified(label, report);
    }
}

/// Both commands read the same header and cut. The active command executes the
/// scope-changing macro redefinition, which Kiln refuses even with A6 enabled.
fn assert_a6_arm_closure(
    second_reads_arm: bool,
    opt_in: bool,
    expected_move: bool,
    conditional: &str,
) {
    let root = test_root("placement-a6");
    let header = root.join("placement.h");
    let first = root.join("first.cpp");
    let second = root.join("second.cpp");
    let policy = root.join("policy");
    let db = root.join("compile_commands.json");
    let store = root.join("store");
    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let vfs = root.join("vfs.json");
    let arm = "#ifdef A6_SCOPE";
    fs::write(
        &header,
        format!(
            "{arm}\n#define WRAP namespace hidden {{\nWRAP\n#undef WRAP\n#define WRAP }}\nWRAP\n#endif\n\
             namespace legacy {{\ninline int move() {{ return 1; }}\n{conditional}namespace {{\n\
             int stay() {{ return 2; }}\nint other() {{ return 3; }}\n}}\n}}\n"
        ),
    )
    .unwrap();
    for (name, source) in [("first", &first), ("second", &second)] {
        fs::write(
            source,
            format!(
                "#include \"placement.h\"\nint {name}() {{ return legacy::move() + legacy::stay() + legacy::other(); }}\n"
            ),
        )
        .unwrap();
    }
    let mut stays = "stay legacy::(anonymous namespace)::stay()\n".to_owned();
    if !conditional.is_empty() {
        stays.push_str("stay legacy::guarded()\nstay legacy::later_hold()\n");
    }
    fs::write(&policy, stays).unwrap();

    let second_flag = if second_reads_arm { "-DA6_SCOPE" } else { "-UA6_SCOPE" };
    let configurations = [(&first, "-UA6_SCOPE"), (&second, second_flag)];
    write_commands(&root, &db, configurations.map(|(file, flag)| (file.as_path(), Some(flag))));

    let mut args =
        os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1", "--closed-world"]);
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", root.as_ref()),
        ("--policy", policy.as_path()),
        ("--store", store.as_path()),
        ("--summary", summary.as_path()),
        ("--patch", patch.as_path()),
        ("--vfs", vfs.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    if opt_in {
        args.push("--placement-assumptions".into());
    }
    let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(status, 0, "{stdout}\n{stderr}");
    let report = json::parse(&fs::read(summary).unwrap()).unwrap();
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    let has_arm = |decisions| {
        let Some(Value::Array(rows)) = get_field(a6, decisions) else { panic!("{a6:?}") };
        rows.iter().any(|row| {
            get_str(row, "file").is_some_and(|file| file.ends_with("placement.h"))
                && get_str(row, "condition_text") == Some(arm)
        })
    };
    assert_eq!(has_arm("closed"), opt_in && !second_reads_arm, "{a6:?}");
    assert_eq!(has_arm("refused"), opt_in && second_reads_arm, "{a6:?}");

    let assumptions = get_field(&report, "rounds").unwrap().as_array().unwrap();
    let used = assumptions.iter().any(|round| {
        get_field(round, "placement_assumptions")
            .is_some_and(|used| get_field(used, "A6-observed-configurations").is_some())
    });
    assert_eq!(used, expected_move, "{assumptions:?}");
    if !conditional.is_empty() {
        assert_same_qualified_facts(&store, &report);
    }

    // A command that takes the scope-changing arm refuses the cuts on A6,
    // but both commands admit them on A8 with one witness (the arm opens and
    // closes `hidden` before `legacy`), so the database closes the wrap.
    let moves = expected_move || (opt_in && second_reads_arm);
    let patch = fs::read_to_string(patch).unwrap_or_default();
    assert_eq!(patch.contains("+namespace acme {"), moves, "{patch}");
    assert_eq!(patch.matches("acme::move()").count(), if moves { 2 } else { 0 }, "{patch}");
    for (file, flag) in configurations {
        let out = oracle::oracle()
            .compile()
            .args(["-std=c++17", "-fsyntax-only", flag, "-ivfsoverlay"])
            .arg(&vfs)
            .arg(file)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}: {}",
            file.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

fn write_commands<'a>(
    root: &Path,
    db: &Path,
    configurations: impl IntoIterator<Item = (&'a Path, Option<&'a str>)>,
) {
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let commands = configurations.into_iter().map(|(file, flag)| {
        let file = file.to_string_lossy().into_owned();
        let arguments = [compiler.clone(), "-std=c++17".to_owned(), "-c".to_owned()]
            .into_iter()
            .chain(flag.map(str::to_owned))
            .chain([file.clone()])
            .map(Value::Str)
            .collect();
        Value::Object(vec![
            ("directory".into(), Value::Str(root.to_string_lossy().into_owned())),
            ("file".into(), Value::Str(file)),
            ("arguments".into(), Value::Array(arguments)),
        ])
    });
    fs::write(db, json::write_pretty(&Value::Array(commands.collect())).unwrap()).unwrap();
}

fn assert_same_qualified_facts(store: &Path, report: &Value) {
    let plan = Digest::from_hex(get_str(report, "plan").unwrap()).unwrap();
    let basis = BasisRoot::from_bytes(&fs::read(store.join("basis.1")).unwrap()).unwrap();
    let store = Store::open(store, Access::Shared).unwrap();
    assert_eq!(basis.observers.len(), 2);
    for observer in basis.observers {
        let facts = |round| {
            let bytes = store.read_shard(&plan, Phase::Map, round, &observer).unwrap().unwrap();
            Shard::from_bytes(&bytes).unwrap().facts.unwrap()
        };
        let qualified = facts(1 << 61);
        assert_ne!(facts(0), qualified, "the member envelope needs a closed assumption");
        assert_eq!(facts(1), qualified, "every member fact must recheck byte for byte");
    }
    let rounds = get_field(report, "rounds").unwrap().as_array().unwrap();
    assert!(
        rounds.iter().all(|round| get_field(round, "basis_verified") == Some(&Value::Bool(true)))
    );
}

#[test]
fn placement_a6_rediscovery_closes_the_fallback_after_a5_is_checked() {
    check_rediscovered_arm(false);
}

#[test]
fn placement_a6_rediscovery_rejects_the_fallback_read_by_another_command() {
    check_rediscovered_arm(true);
}

/// `DiscoverAll` admits `WP217_FALLBACK` through A5, without waiving `#else`.
/// A third command defines `WP217_FALLBACK` non-neutrally, so A5 refuses it and
/// rediscovery runs with only `WP217_SEED` allowed, where Kiln instead waives
/// the inactive `#else`. The second command reads `fallback.h` *after* its own
/// cut, so it cannot supply a placement answer for `edit.cpp` but can still
/// veto the rediscovered arm.
fn check_rediscovered_arm(active: bool) {
    let root = test_root("placement-a6-rediscovery");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let edit = src.join("edit.cpp");
    let other = src.join("other.cpp");
    let non_neutral = src.join("non_neutral.cpp");
    fs::write(
        src.join("fallback.h"),
        "#ifndef WP217_FALLBACK\n#define WP217_FALLBACK 10\n#endif\n\
         static int fallback() {\n#ifndef LIVE\n  return 1;\n#else\n  return WP217_FALLBACK;\n\
         #endif\n}\n",
    )
    .unwrap();
    fs::write(
        &edit,
        "#include \"fallback.h\"\nnamespace legacy {\nint move() { return 1; }\n\
         int stay() { return 2; }\n}\nint main() { return legacy::move() + legacy::stay() - 3; }\n",
    )
    .unwrap();
    // Ensure a nonempty A5 allowlist AND an independently closed A6 cut.
    // The old checked pass therefore asked Kiln with A6 enabled, but
    // rejected the new arm because its receipt covered only WP217_SCOPE.
    fs::write(
        &other,
        "#ifndef WP217_SEED\n#define WP217_SEED 11\n#endif\nint count = WP217_SEED;\n\
         #ifdef WP217_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
         #define WRAP }\nWRAP\n#endif\nnamespace legacy {\nint seed() { return 4; }\n\
         int fixed() { return 5; }\n}\n#include \"fallback.h\"\n\
         int other() { return legacy::seed() + legacy::fixed(); }\n",
    )
    .unwrap();
    fs::write(&non_neutral, "int unrelated() { return 0; }\n").unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::stay()\nstay legacy::fixed()\n").unwrap();
    let db = root.join("compile_commands.json");
    let flag = if active { "-DLIVE" } else { "-ULIVE" };
    write_commands(
        &src,
        &db,
        [
            (edit.as_path(), None),
            (other.as_path(), Some(flag)),
            (non_neutral.as_path(), Some("-DWP217_FALLBACK=namespace")),
        ],
    );

    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let vfs = root.join("vfs.json");
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--closed-world",
        "--placement-assumptions",
    ]);
    for (name, path) in [
        ("--db", &db),
        ("--owned", &src),
        ("--policy", &policy),
        ("--store", &root.join("store")),
        ("--summary", &summary),
        ("--patch", &patch),
        ("--vfs", &vfs),
    ] {
        args.extend([name.into(), path.as_os_str().to_owned()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let report = json::parse(&fs::read(summary).unwrap()).unwrap();
    assert_eq!(get_str(&report, "plan_state"), Some("complete"));
    assert_rediscovery_receipts(&report, active);
    // `other.cpp` vetoes the A6 arm, but it never reads `edit.cpp`: on A8
    // only `edit.cpp` carries the obligation for its cuts, so they move
    // either way, without a pin.
    assert_eq!(super::get_u64(&report, "pins_added"), Some(0));

    let patch = fs::read_to_string(patch).unwrap();
    assert!(patch.contains("acme::seed() + legacy::fixed()"), "{patch}");
    assert!(patch.contains("acme::move() + legacy::stay()"), "{patch}");
    assert_eq!(super::clang_runs_fixture(&edit, &root.join("post"), Some(&vfs)), 0);
    let result = oracle::oracle()
        .compile()
        .args(["-std=c++17", "-fsyntax-only", flag, "-ivfsoverlay"])
        .arg(&vfs)
        .arg(&other)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
}

fn assert_rediscovery_receipts(report: &Value, active: bool) {
    let assumptions = get_field(report, "assumptions").unwrap();
    let a5 = get_field(assumptions, "a5").unwrap();
    assert_eq!(
        get_field(a5, "allowed").unwrap().as_array().unwrap(),
        &[Value::Str("WP217_SEED".into())]
    );
    assert!(
        get_field(a5, "refused").unwrap().as_array().unwrap().iter().any(|row| get_str(
            row, "name"
        ) == Some(
            "WP217_FALLBACK"
        )),
        "{a5:?}"
    );
    let a6 = get_field(assumptions, "a6").unwrap();
    let closed = get_field(a6, "closed").unwrap().as_array().unwrap();
    assert!(closed.iter().any(|row| get_str(row, "condition_text") == Some("#ifdef WP217_SCOPE")));
    let fallback = |row: &Value| {
        get_str(row, "file").is_some_and(|file| file.ends_with("fallback.h"))
            && get_str(row, "condition_text") == Some("#else")
    };
    assert_eq!(closed.iter().any(fallback), !active, "{a6:?}");
    let refused = get_field(a6, "refused").unwrap().as_array().unwrap();
    let blocker = refused.iter().find(|row| fallback(row));
    assert_eq!(blocker.is_some(), active, "{a6:?}");
    if let Some(blocker) = blocker {
        let units = get_field(report, "units").unwrap().as_array().unwrap();
        let other = units
            .iter()
            .find(|unit| get_str(unit, "main_path").is_some_and(|file| file.ends_with("other.cpp")))
            .unwrap();
        assert_eq!(get_str(blocker, "observer").unwrap(), get_str(other, "observer").unwrap());
    }
}

/// F1: prove A5 allowlists reach every `RequalSession` constructor in
/// `retained.rs`:
/// - (a) `check_root_cut` (`with_split_segments_options` on a macro-opened split)
/// - (b) `session()` split branch (`with_split_segments_options` with an added
///   `using namespace` pair on a wrapped opening)
/// - (c) `session()` retained-openings branch (`with_retained_openings_options`
///   with an added `using namespace` pair when openings are unsplit)
#[test]
fn placement_a5_reaches_all_requal_session_constructors() {
    let prelude = "#ifndef UINT64_MAX\n#define UINT64_MAX 0xffffffffffffffffULL\n#endif\n\
                   unsigned long long capacity = UINT64_MAX;\n";
    let cases = [
        (
            "check-root-cut",
            format!(
                "{prelude}#define OPEN_LEGACY namespace legacy {{\n#define CLOSE_LEGACY }}\n\
                 OPEN_LEGACY\nint stay() {{ return 2; }}\nint move() {{ return 1; }}\nCLOSE_LEGACY\n\
                 int main() {{ return legacy::move() + legacy::stay() - 3; }}\n"
            ),
            "acme::move()",
        ),
        (
            "session-split-segments",
            format!(
                "{prelude}namespace legacy {{\nnamespace sys {{\nvoid run();\n\
                 int moving() {{ return 1; }}\n}}\n}}\nusing namespace legacy;\n\
                 void sys::run() {{}}\n\
                 int main() {{ sys::run(); return legacy::sys::moving() - 1; }}\n"
            ),
            "void ::legacy::sys::run()",
        ),
        (
            "session-retained-openings",
            format!(
                "{prelude}namespace legacy {{ namespace sys {{ void run(); }} }}\n\
                 namespace legacy {{ namespace sys {{ int moving() {{ return 1; }} }} }}\n\
                 using namespace legacy;\n\
                 void sys::run() {{}}\n\
                 int main() {{ sys::run(); return legacy::sys::moving() - 1; }}\n"
            ),
            "void ::legacy::sys::run()",
        ),
    ];

    for (label, code, expected_edit) in cases {
        let root = test_root(&format!("wp217-f1-{label}"));
        let source = root.join("edit.cpp");
        let policy = root.join("policy");
        let db = root.join("compile_commands.json");
        let summary = root.join("summary.json");
        let patch = root.join("change.patch");
        let vfs = root.join("vfs.json");
        fs::write(&source, &code).unwrap();
        let stay_name = if label == "check-root-cut" {
            "stay legacy::stay()\n"
        } else {
            "stay legacy::sys::run\n"
        };
        fs::write(&policy, stay_name).unwrap();
        write_commands(&root, &db, [(source.as_path(), None)]);

        let mut args = os(&[
            "migrate",
            "run",
            "--from",
            "legacy",
            "--to",
            "acme",
            "-j",
            "1",
            "--closed-world",
            "--placement-assumptions",
        ]);
        for (flag, path) in [
            ("--db", db.as_path()),
            ("--owned", root.as_ref()),
            ("--policy", policy.as_path()),
            ("--store", &root.join("store")),
            ("--summary", summary.as_path()),
            ("--patch", patch.as_path()),
            ("--vfs", vfs.as_path()),
        ] {
            args.extend([flag.into(), path.as_os_str().to_owned()]);
        }
        let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
        assert_eq!(status, 0, "{label}: {stdout}\n{stderr}");
        let report = json::parse(&fs::read(&summary).unwrap()).unwrap();
        assert_eq!(get_str(&report, "plan_state"), Some("complete"), "{label}: {report:?}");
        let a5 = get_field(get_field(&report, "assumptions").unwrap(), "a5").unwrap();
        let allowed = get_field(a5, "allowed").unwrap().as_array().unwrap();
        assert!(
            allowed.contains(&Value::Str("UINT64_MAX".to_owned())),
            "{label}: expected UINT64_MAX allowed: {a5:?}"
        );
        let patch_text = fs::read_to_string(&patch).unwrap_or_default();
        assert!(
            patch_text.contains(expected_edit),
            "{label}: expected `{expected_edit}` in patch:\n{patch_text}"
        );
        assert_eq!(super::clang_runs_fixture(&source, &root.join("post"), Some(&vfs)), 0);
    }
}

/// F11: pin the `ev.unknown != 0` rediscovery trigger in `Report::prepare`.
///
/// At Kiln `833461032d` (WP-5392), `DiscoverAll + A6` already yields to any
/// exact A6 alternative on a single hazard, so `AssumedExternalMacros::Unknown`
/// only survives discovery when a hazard has no exact A6 fallback. When the
/// same cut also carries an exact A6 arm (`#ifdef WP217_SCOPE`), discovery
/// records both `ev.unknown > 0` and that provisional arm (with `a5.names`
/// empty and `a5.refused` empty, so `!ev.names.is_subset(&names)` is false).
/// Rediscovery under the frozen allowlist must re-run for `edit.cpp` and
/// replace its provisional answer with Kiln's refusal so `close_arms` does not
/// falsely close `#ifdef WP217_SCOPE` for an uncertified cut.
#[test]
fn placement_a6_rediscovery_replaces_unknown_a5_provisional_arm() {
    let root = test_root("wp217-f11-unknown-rediscovery");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let edit = src.join("edit.cpp");
    let other = src.join("other.cpp");
    fs::write(
        &edit,
        "inline int plain_func() { return 1; }\n\
         #ifndef WP217_ALIAS\n\
         #define WP217_ALIAS plain_func\n\
         #endif\n\
         inline int use_alias() { return WP217_ALIAS(); }\n\
         #ifdef WP217_SCOPE\n\
         #define WRAP namespace hidden {\n\
         WRAP\n\
         #undef WRAP\n\
         #define WRAP }\n\
         WRAP\n\
         #endif\n\
         namespace legacy {\n\
         int move() { return 1; }\n\
         int stay() { return 2; }\n\
         }\n\
         int main() { return legacy::move() + legacy::stay() + use_alias() - 4; }\n",
    )
    .unwrap();
    fs::write(&other, "int unrelated() { return 0; }\n").unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::stay()\n").unwrap();
    let db = root.join("compile_commands.json");
    write_commands(
        &src,
        &db,
        [(edit.as_path(), Some("-DWP217_ALIAS=plain_func")), (other.as_path(), None)],
    );

    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let vfs = root.join("vfs.json");
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--closed-world",
        "--placement-assumptions",
    ]);
    for (name, path) in [
        ("--db", &db),
        ("--owned", &src),
        ("--policy", &policy),
        ("--store", &root.join("store")),
        ("--summary", &summary),
        ("--patch", &patch),
        ("--vfs", &vfs),
    ] {
        args.extend([name.into(), path.as_os_str().to_owned()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let report = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let assumptions = get_field(&report, "assumptions").unwrap();
    let a5 = get_field(assumptions, "a5").unwrap();
    assert!(
        super::get_u64(a5, "unknown_dependencies").unwrap_or(0) > 0,
        "expected DiscoverAll Unknown A5 dependency: {a5:?}"
    );
    assert!(
        get_field(a5, "allowed").unwrap().as_array().unwrap().is_empty(),
        "expected no allowed A5 names so only ev.unknown != 0 triggers rediscovery: {a5:?}"
    );
    assert!(
        get_field(a5, "refused").unwrap().as_array().unwrap().is_empty(),
        "expected no refused A5 names so !ev.names.is_subset(&names) is false: {a5:?}"
    );
    let a6 = get_field(assumptions, "a6").unwrap();
    assert!(
        get_field(a6, "closed").unwrap().as_array().unwrap().is_empty(),
        "rediscovery must drop provisional A6 arm on Unknown-A5 refused cut: {a6:?}"
    );
    assert_eq!(super::get_u64(a6, "closed_cuts"), Some(0), "{a6:?}");
    assert_eq!(super::get_u64(a6, "waived_arms"), Some(0), "{a6:?}");
    // The cut that rediscovery refuses on A5 and A6 is read by `edit.cpp`
    // alone, which admits it on A8: it moves without a pin.
    assert_eq!(super::get_u64(&report, "pins_added"), Some(0), "{report:?}");
    let patch = fs::read_to_string(&patch).unwrap();
    assert!(patch.contains("acme::move() + legacy::stay()"), "{patch}");
    assert_eq!(super::clang_runs_fixture(&edit, &root.join("post"), Some(&vfs)), 0);
}
