//! Review probe (WP-266): a pin the publication gate adds (`source=verify_gate`)
//! has an `adopted` line, as `spec/harness.md` §6.6 says every adopted pin does.
//! Fixture: `wp250_publication`'s unparsable reader (its gate pins and freezes).
use super::*;

const RO_H: &str = "#pragma once
namespace legacy {
template <class T> struct Expected { T value; };
namespace remarks {
struct P { int v; };
Expected<P> make();
}
}
";

const DEFINITION: &str = "Expected<P> remarks::make() { return Expected<P>{P{3}}; }\n";

fn files() -> Vec<(&'static str, String)> {
    vec![
        ("dep/ro.h", RO_H.to_owned()),
        ("dep/use.h", "#pragma once\ninline int use_it() { return remarks::moved_remark(); }\n".to_owned()),
        (
            "api.h",
            "#pragma once\nnamespace legacy {\nnamespace remarks {\ninline int moved_remark() { return 4; }\n}\n}\n"
                .to_owned(),
        ),
        (
            "tools.h",
            "#pragma once\nnamespace legacy {\nnamespace tools {\ninline int tool() { return 2; }\n}\n}\n"
                .to_owned(),
        ),
        (
            "main.cpp",
            format!(
                "#include \"dep/ro.h\"
#include \"api.h\"
using namespace legacy;
using namespace legacy::remarks;
#include \"dep/use.h\"
{DEFINITION}int main() {{ return (::legacy::remarks::make().value.v == 3 && use_it() == 4) ? 0 : 1; }}
"
            ),
        ),
        (
            "other.cpp",
            "#include \"api.h\"
#include \"tools.h\"
int z() { return legacy::tools::tool() + legacy::remarks::moved_remark(); }
"
            .to_owned(),
        ),
    ]
}

#[test]
fn zz_wp266_gate_pins_have_verify_gate_adopted_lines() {
    let root = test_root("zz-wp266-gate");
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files() {
        fs::write(src.join(path), text).unwrap();
    }
    let tus = ["main.cpp", "other.cpp"];
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &tus);
    let policy = root.join("policy.txt");
    fs::write(&policy, "").unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.clone()),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--policy", policy),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared.decl")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src.clone()),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let rounds = rounds_of(&summary);
    let n = rounds.len();
    let gate_pins: u64 = rounds
        .iter()
        .filter_map(|r| get_field(r, "publication"))
        .filter_map(|g| get_u64(g, "pins_added"))
        .sum();
    assert!(gate_pins > 0, "the gate pinned something: {summary:?}");
    let pins: String = (1..=n)
        .map(|r| fs::read_to_string(root.join(format!("store/pins-explain.{r}"))).unwrap())
        .collect();
    let adopted: Vec<Vec<&str>> = pins
        .lines()
        .filter(|l| l.starts_with("adopted\t"))
        .map(|l| l.split('\t').collect())
        .collect();
    let stay = fs::read_to_string(root.join(format!("store/stay-explain.{n}"))).unwrap();
    let s6: Vec<&str> = stay
        .lines()
        .filter(|l| l.starts_with("S6\tpin\t"))
        .map(|l| l.split('\t').nth(3).unwrap())
        .collect();
    assert!(!s6.is_empty(), "{stay}");
    for key in &s6 {
        assert!(adopted.iter().any(|c| c[1] == *key), "S6 pin {key} has no adopted line\n{pins}\n{stay}");
    }
    assert!(
        adopted.iter().any(|c| c[3] == "source=verify_gate"),
        "no verify_gate line for {gate_pins} gate pin(s)\n{pins}\n{stay}"
    );
    assert!(!adopted.iter().any(|c| c[3] == "source=none"), "{pins}");
}
