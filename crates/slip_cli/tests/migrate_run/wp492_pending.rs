//! WP-553. A reader withdrawn during rollback keeps its original tier
//! and the final gate lists the unchanged group on the actual image.
use super::*;

pub(super) const SKIPPED: &str = "#ifndef OWN_FLAG\n#include \"missing.h\"\n#endif\n";

fn pending() -> String {
    format!("{CLEAR}#define OWN_FLAG 1\n#include \"dep/observe.h\"\n")
}

/// WP-609. The group makes the order unit of a.cpp indeterminate, so the gate
/// rejects the reader. Before, it held the reader for its nomination. WP-627
/// is to give the row back, and `nomination_only` with it.
pub(super) fn rejected_once(summary: &Value) {
    let gates: Vec<_> = rounds_of(summary).iter().filter_map(|r| r.get("publication")).collect();
    let [first, last] = gates[..] else { panic!("{gates:?}") };
    for gate in [first, last] {
        assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
        for key in ["nomination_only", "unverified", "pins_added"] {
            assert_eq!(get_u64(gate, key), Some(0));
        }
        assert!(gate.get("no_pre_image").unwrap().as_array().unwrap().is_empty());
    }
    let [rejected] = first.get("rejected").unwrap().as_array().unwrap() else {
        panic!("{first:?}")
    };
    assert_eq!(rejected.get("observer"), unit(summary, "/a.cpp").get("observer"));
    assert_eq!(get_u64(first, "frozen_added"), Some(1));
    assert!(last.get("rejected").unwrap().as_array().unwrap().is_empty());
    assert_eq!(get_u64(last, "frozen_added"), Some(0));
    assert!(get_u64(last, "verify_round") > get_u64(first, "verify_round"));
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(frozen.len(), 2);
}

/// With judge passes the rejection comes one round earlier than the hold did,
/// and two pins fewer are needed: `pick` moves too. Both images are built and
/// run by two compilers.
pub(super) fn judged_image(root: &Path, summary: &Value) {
    assert_eq!(get_u64(summary, "pins_added"), Some(1));
    let last = rounds_of(summary).last().unwrap();
    assert_eq!(get_u64(last, "m4.rq.cert.post"), Some(1));
    let patch = root.join("final.patch");
    assert!(
        fs::read_to_string(&patch)
            .unwrap()
            .contains("+template<class T> int call(T t) { return acme::pick(t); }")
    );
    let post = root.join("post");
    fs::create_dir_all(post.join("dep")).unwrap();
    for file in ["m.cpp", "dep/lookup.h"] {
        fs::copy(root.join("src").join(file), post.join(file)).unwrap();
    }
    let status =
        proc::tool("patch").args(["-p0", "-s", "-i"]).arg(&patch).current_dir(&post).status();
    assert!(status.unwrap().success());
    let driver = root.join("driver.cpp");
    fs::write(
        &driver,
        "#include <cstdlib>\nint instantiate();\n\
        static int seen = instantiate() == 42 ? 0 : (std::_Exit(9), 1);\n",
    )
    .unwrap();
    // A subject has no PATH, so g++ is told where its linker is.
    let subject = oracle::find_subject(&["g++-14"]).expect("g++-14");
    let gcc = || {
        let mut gcc = subject.command();
        gcc.arg(format!("-B{}/", subject.path().parent().unwrap().display()));
        gcc
    };
    for image in [root.join("src"), post] {
        for (name, mut compiler) in [("clang", oracle::oracle().link()), ("gcc", gcc())] {
            let executable = root.join(format!("run-{name}"));
            let output = compiler
                .args(["-std=c++20", "-w"])
                .args([&image.join("m.cpp"), &driver])
                .arg("-o")
                .arg(&executable)
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            let status = proc::program(&executable).status().unwrap();
            assert_eq!(status.code(), Some(0), "{name} {}", image.display());
        }
    }
}

/// The same with a writer that q.cpp shares. The gate that sees a.cpp again
/// rejects it once more and pins the writer. Before, the gate held a.cpp and
/// the retry after it gave the same pin, `shared_with_held_reader`.
pub(super) fn rejected_twice(summary: &Value) {
    let rounds = rounds_of(summary);
    let gates: Vec<_> = rounds.iter().filter_map(|r| r.get("publication")).collect();
    assert_eq!((rounds.len(), gates.len()), (6, 3));
    for (gate, [frozen, pins]) in gates.iter().zip([[1, 0], [0, 1], [0, 0]]) {
        assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
        assert_eq!(get_u64(gate, "nomination_only"), Some(0));
        assert_eq!(get_u64(gate, "unverified"), Some(0));
        assert_eq!(get_u64(gate, "frozen_added"), Some(frozen));
        assert_eq!(get_u64(gate, "pins_added"), Some(pins));
        let rejected = gate.get("rejected").unwrap().as_array().unwrap();
        assert_eq!(rejected.len() as u64, frozen + pins);
        for row in rejected {
            assert_eq!(row.get("observer"), unit(summary, "/a.cpp").get("observer"));
        }
    }
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    for (file, cause, round) in [("/q.cpp", "inline_view", 3), ("/a.cpp", "verify_rejected", 4)] {
        let reader =
            frozen.iter().find(|r| get_str(r, "main_path").unwrap().ends_with(file)).unwrap();
        assert_eq!(get_str(reader, "cause"), Some(cause));
        assert_eq!(get_u64(reader, "first_failed_round"), Some(round));
    }
    let pins = summary.get("stayer_census").unwrap().get("pinned_by_class").unwrap();
    assert_eq!(get_u64(pins, "verify_rejected"), Some(1));
}

fn unchanged_group(root: &Path, summary: &Value) {
    let checked = rounds_of(summary).last().unwrap().get("publication").unwrap();
    assert_eq!(checked.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(checked, "nomination_only"), Some(0));
    assert_eq!(get_u64(checked, "unverified"), Some(0));
    assert!(summary.get("refutations").unwrap().as_array().unwrap().is_empty());
    wp553_pending::listed(summary, &["/a.cpp"]);
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    let a = frozen.iter().find(|r| get_str(r, "main_path").unwrap().ends_with("/a.cpp")).unwrap();
    assert_eq!(get_str(a, "cause"), Some("verify_rejected"));
    assert_eq!(a.get("observer"), unit(summary, "/a.cpp").get("observer"));
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(summary, "plan_state"), Some("partial"));
    assert!(get_str(summary, "overlay").is_some());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let files: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
    assert_eq!(files, ["m.cpp"]);
}

#[test]
fn wp492_withdrawn_reader_carries_the_unchanged_group() {
    for judge in ["0", "4"] {
        let root = test_root(&format!("wp492-pending-{judge}"));
        let summary = strict_run(
            &root,
            &pending(),
            judge,
            wp438_judge::SOURCE,
            (DEP, "using namespace yaml;\n"),
            Q,
            &["--max-rounds", "20"],
        );
        rejected_once(&summary);
        unchanged_group(&root, &summary);
        if judge != "0" {
            judged_image(&root, &summary);
        }
    }
}

#[test]
fn wp492_shared_writer_retry_carries_the_unchanged_group() {
    let root = test_root("wp492-pending-shared");
    let summary = strict_run(
        &root,
        &pending(),
        "0",
        "namespace legacy { int spare(); }\n",
        (DEP, "#ifndef OMIT\nusing namespace yaml;\nnamespace legacy { int shared(); }\n#endif\n"),
        &format!("{Q}#define OMIT\n#include \"uses.h\"\n"),
        &["--max-rounds", "4", "--max-pins", "2"],
    );
    rejected_twice(&summary);
    check_shared_pin(&summary);

    // WP-496 counts only published pins. The fifth round adopted the
    // shared pin, and the sixth kept precisely that writer at home.
    let retry = fs::read_to_string(root.join("store/pins-explain.5")).unwrap();
    let [line] = &retry.lines().collect::<Vec<_>>()[..] else { panic!("{retry}") };
    let fields = line.split('\t').collect::<Vec<_>>();
    assert_eq!(fields[0], "adopted");
    let key = fields[1];
    assert_eq!(&fields[2..4], &["verify_rejected", "source=verify_gate"]);
    assert_eq!(fields[4], format!("subject={key}"));
    let stay = fs::read_to_string(root.join("store/stay-explain.6")).unwrap();
    let writer = format!("S6\tpin\tlegacy::shared()\t{key}\t");
    assert!(stay.lines().any(|line| line.starts_with(&writer)), "{stay}");

    unchanged_group(&root, &summary);
}

#[test]
fn wp492_ordinary_gate_lists_the_carried_row() {
    let (patch, summary) = run(
        "wp492-pending-ordinary",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", &pending()),
            ("dep/observe.h", SKIPPED),
            ("b.cpp", B),
        ],
        &["a.cpp", "b.cpp"],
    );
    // WP-609. The group makes the order unit indeterminate, which rejects
    // the reader. The move is right; WP-627 is to give it back.
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(summary.get("refutations").unwrap().as_array().unwrap().is_empty());
    wp553_pending::listed(&summary, &["/a.cpp"]);
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(frozen.len(), 1);
    assert_eq!(frozen[0].get("observer"), unit(&summary, "/a.cpp").get("observer"));
    assert_eq!(get_str(&frozen[0], "cause"), Some("verify_rejected"));
    assert!(patch.is_empty(), "{patch}");
}
