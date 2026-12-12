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

/// A guard in a unit that also declares the guarded namespace on `M` with an
/// opening of its own (`a.cpp` declares `legacy::remarks::own()`, a mover,
/// before the header `g.h` whose pair `b.cpp` also reads without movers). The
/// shared header `l.h`'s leader is respelled in `a.cpp` (a real `M` opening)
/// and kept in `c.cpp`. Records what the contested site pins (a guard-only
/// mutant of `presence` would add the guard movers here).
#[test]
fn zz160r2_driver_guard_beside_own_opening() {
    let g = "#pragma once\n#include \"h.h\"\nusing namespace legacy;\nusing namespace legacy::remarks;\n";
    let l = "#pragma once\n#include \"h.h\"\ninline int lead() { return remarks::Magic; }\n";
    let a = "#include \"h.h\"\nnamespace legacy { namespace remarks { int own() { return 0; } } }\n#include \"g.h\"\n#include \"l.h\"\nint g() { return lead() + own(); }\n";
    let b = "#include \"g.h\"\nint b() { return Magic - 7; }\n";
    let c = "#include \"h.h\"\nnamespace legacy { int mm(); }\nusing namespace legacy;\n#include \"l.h\"\nint c() { return lead() - 7 + legacy::mm(); }\n";
    let m = "#include \"h.h\"
int g(); int b(); int c();
namespace legacy { namespace remarks { int other() { return 0; } } }
namespace legacy { int mm() { return 0; } }
int main() { return g() + b() + c() + legacy::remarks::other() - 7; }
";
    let files = [("h.h", ZH), ("m.cpp", m), ("g.h", g), ("l.h", l), ("a.cpp", a), ("b.cpp", b), ("c.cpp", c)];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("b.cpp", &[]), ("c.cpp", &[]), ("m.cpp", &[])];
    let stay = "stay legacy::remarks::Magic\nstay legacy::yaml::remarks::Deep\n";
    let mut errs = Vec::new();
    for (i, policy) in [stay.to_string(), format!("{stay}stay legacy::mm\n")].iter().enumerate() {
        match common::migrate_driver::run_inline_case(
            &format!("zz160r2_own_{i}"),
            rule(),
            policy,
            &files,
            &[],
            "refused",
            &[],
            Some(obs),
        ) {
            Ok(r) => eprintln!(
                "ZZ2D zz160r2_own_{i}: state={:?} refusals={:?}",
                r.edit_set.as_ref().map(|e| e.state),
                r.rendered_refusals
            ),
            Err(e) => {
                eprintln!("ZZ2D zz160r2_own_{i}: driver error: {e}");
                errs.push(e);
            }
        }
    }
    assert!(errs.is_empty(), "{errs:?}");
}

/// Control of the test above without `b.cpp`, so no guard is written: the
/// same contest from the moving opening alone.
/// (was) A guard in a unit that also declares the guarded namespace on `M` with an
/// opening of its own (`a.cpp` declares `legacy::remarks::own()`, a mover,
/// before the header `g.h` whose pair `b.cpp` also reads without movers). The
/// shared header `l.h`'s leader is respelled in `a.cpp` (a real `M` opening)
/// and kept in `c.cpp`. Records what the contested site pins (a guard-only
/// mutant of `presence` would add the guard movers here).
#[test]
fn zz160r2_driver_own_opening_no_guard() {
    let g = "#pragma once\n#include \"h.h\"\nusing namespace legacy;\nusing namespace legacy::remarks;\n";
    let l = "#pragma once\n#include \"h.h\"\ninline int lead() { return remarks::Magic; }\n";
    let a = "#include \"h.h\"\nnamespace legacy { namespace remarks { int own() { return 0; } } }\n#include \"g.h\"\n#include \"l.h\"\nint g() { return lead() + own(); }\n";
    let b = "#include \"g.h\"\nint b() { return Magic - 7; }\n";
    let c = "#include \"h.h\"\nnamespace legacy { int mm(); }\nusing namespace legacy;\n#include \"l.h\"\nint c() { return lead() - 7 + legacy::mm(); }\n";
    let m = "#include \"h.h\"
int g(); int b(); int c();
namespace legacy { namespace remarks { int other() { return 0; } } }
namespace legacy { int mm() { return 0; } }
int b() { return 0; }
int main() { return g() + b() + c() + legacy::remarks::other() - 7; }
";
    let files = [("h.h", ZH), ("m.cpp", m), ("g.h", g), ("l.h", l), ("a.cpp", a), ("c.cpp", c)];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("c.cpp", &[]), ("m.cpp", &[])];
    let stay = "stay legacy::remarks::Magic\nstay legacy::yaml::remarks::Deep\n";
    let mut errs = Vec::new();
    for (i, policy) in [stay.to_string(), format!("{stay}stay legacy::mm\n")].iter().enumerate() {
        match common::migrate_driver::run_inline_case(
            &format!("zz160r2_noguard_{i}"),
            rule(),
            policy,
            &files,
            &[],
            "refused",
            &[],
            Some(obs),
        ) {
            Ok(r) => eprintln!(
                "ZZ2D zz160r2_noguard_{i}: state={:?} refusals={:?}",
                r.edit_set.as_ref().map(|e| e.state),
                r.rendered_refusals
            ),
            Err(e) => {
                eprintln!("ZZ2D zz160r2_noguard_{i}: driver error: {e}");
                errs.push(e);
            }
        }
    }
    assert!(errs.is_empty(), "{errs:?}");
}
