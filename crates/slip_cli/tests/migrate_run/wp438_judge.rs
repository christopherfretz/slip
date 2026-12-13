use super::*;

const SOURCE: &str = r#"
#include "dep/lookup.h"
namespace legacy::detail {
struct Number { int n; };
Number &operator+=(Number &, long);
int hash_value(Number);
}
Number &detail::operator+=(Number &a, long b) { a.n += int(b); return a; }
int detail::hash_value(Number a) { return a.n; }
int main() { Number a{1}; return detail::hash_value(a += 3L) - 4; }
"#;

fn run(root: &Path, limit: &str) -> Value {
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    fs::write(src.join("m.cpp"), SOURCE).unwrap();
    fs::write(
        dep.join("lookup.h"),
        "namespace legacy::detail {\n#if 1\ninline int fixed() { return 0; }\n#endif\n}\n\
         using namespace legacy;\nusing namespace detail;\n",
    )
    .unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp"]);
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--judge-rounds",
        limit,
    ]);
    let summary = root.join("summary.json");
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", dep),
        ("--store", root.join("store")),
        ("--summary", summary.clone()),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    json::parse(&fs::read(summary).unwrap()).unwrap()
}

fn count(summary: &Value, name: &str) -> u64 {
    get_field(summary, "rounds")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .filter_map(|round| get_u64(round, name))
        .sum()
}

#[test]
fn wp438_post_parse_certifies_the_conditional_namespace_view() {
    let disabled = test_root("wp438-judge-disabled");
    let summary = run(&disabled, "0");
    assert_eq!(count(&summary, "m4.rq.judge.passes"), 0, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.cert.post"), 0, "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("refused"), "{summary:?}");

    let enabled = test_root("wp438-judge-enabled");
    let summary = run(&enabled, "4");
    let passes = count(&summary, "m4.rq.judge.passes");
    assert!((1..=4).contains(&passes), "{summary:?}");
    assert!(count(&summary, "m4.rq.cert.post") > 0, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.unobserved"), 0, "{summary:?}");
    let records: Vec<_> = get_field(&summary, "rounds")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .filter_map(|round| get_field(round, "judge_passes").and_then(Value::as_array))
        .flatten()
        .collect();
    assert_eq!(records.len() as u64, passes);
    let final_pass = records.last().unwrap();
    assert_eq!(get_str(final_pass, "overlay"), get_str(&summary, "overlay"));
    assert_eq!(get_u64(final_pass, "m4.rq.cert.post"), Some(count(&summary, "m4.rq.cert.post")));
    assert_eq!(get_u64(final_pass, "judge_unattributed"), Some(0));
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let patch = fs::read_to_string(enabled.join("final.patch")).unwrap();
    assert!(patch.contains("acme::detail::hash_value"), "{patch}");
    assert!(
        !patch.lines().any(|line| {
            (line.starts_with("--- ") || line.starts_with("+++ ")) && line.contains("dep/lookup.h")
        }),
        "{patch}"
    );
    wp343_compile_image(
        "wp438",
        &enabled.join("src"),
        &enabled.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}
