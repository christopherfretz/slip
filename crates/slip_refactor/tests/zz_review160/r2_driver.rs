//! Review probes, round 2, through the in-process migrate driver. Self-contained
//! (runs at the PR head and at its merge base).

use super::*;

const ZH: &str = "#pragma once
namespace legacy { namespace remarks { constexpr int Magic = 7; } }
namespace legacy { namespace yaml { namespace remarks { constexpr int Deep = 9; } } }
";
const ZM: &str = "#include \"h.h\"
int g();
namespace legacy { namespace remarks { int other() { return 0; } } }
namespace legacy { namespace yaml { namespace remarks { int deep() { return 0; } } } }
namespace legacy { int mm() { return 0; } }
int main() { return g() + legacy::remarks::other() + legacy::yaml::remarks::deep() - 7; }
";
const ZA: &str = "#include \"h.h\"\nusing namespace legacy;\nusing namespace legacy::remarks;\n#include \"l.h\"\nint g() { return lead(); }\n";
const ZC: &str = "#include \"h.h\"\nnamespace legacy { int mm(); }\nusing namespace legacy;\n#include \"l.h\"\nint c() { return lead() - 7 + legacy::mm(); }\n";

fn zz2_driver(tag: &str, l: &str) {
    let files = [("h.h", ZH), ("m.cpp", ZM), ("l.h", l), ("a.cpp", ZA), ("c.cpp", ZC)];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("m.cpp", &[]), ("c.cpp", &[])];
    let stay = "stay legacy::remarks::Magic\nstay legacy::yaml::remarks::Deep\n";
    let mut errs = Vec::new();
    for (i, policy) in [stay.to_string(), format!("{stay}stay legacy::mm\n")].iter().enumerate() {
        let res = common::migrate_driver::run_inline_case(
            &format!("{tag}_{i}"),
            rule(),
            policy,
            &files,
            &[],
            "refused",
            &[],
            Some(obs),
        );
        match res {
            Ok(r) => eprintln!(
                "ZZ2D {tag}_{i}: state={:?} refusals={:?}",
                r.edit_set.as_ref().map(|e| e.state),
                r.rendered_refusals
            ),
            Err(e) => {
                eprintln!("ZZ2D {tag}_{i}: driver error: {e}");
                errs.push(e);
            }
        }
    }
    assert!(errs.is_empty(), "{tag}: {errs:?}");
}

/// The leader of the shared header in a macro body defined in that header.
/// The contested site must pin a key (WD4), never none.
#[test]
fn zz160r2_driver_macro_leader_shared_header() {
    zz2_driver(
        "zz160r2_drv_macro",
        "#pragma once\n#include \"h.h\"\n#define ZZ_LEAD remarks::Magic\ninline int lead() { return ZZ_LEAD; }\n",
    );
}

/// A function-like macro whose body holds the leader.
#[test]
fn zz160r2_driver_fn_macro_leader_shared_header() {
    zz2_driver(
        "zz160r2_drv_fnmacro",
        "#pragma once\n#include \"h.h\"\n#define ZZ_LEAD(x) (remarks::Magic + (x))\ninline int lead() { return ZZ_LEAD(0); }\n",
    );
}

/// Control: the plain leader of review r1 F1.
#[test]
fn zz160r2_driver_plain_leader_shared_header() {
    zz2_driver(
        "zz160r2_drv_plain",
        "#pragma once\n#include \"h.h\"\ninline int lead() { return remarks::Magic; }\n",
    );
}
