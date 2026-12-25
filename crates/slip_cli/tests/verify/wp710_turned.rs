//! WP-710: how a verify job learns the outcomes of the before image
//! (`spec/verify.md` §2.1 rule (2)): one more parse for a reader whose
//! directives the change could turn, none for the others, and a refusal where
//! the two images cannot be compared.

use super::{Fixture, VerdictKind, assert_verdict, declare, get, image};

const OWN: &str =
    "#pragma once\n#define OWN_NS old::size\nnamespace old { struct T { int v; }; }\n";
const HEAD: &str = "#pragma once\n#define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n";
/// Two openers with one outcome in both images.
const STAYS: &str = "#if __has_include(DEP_S(dep/x/OWN_NS.h))\n#include \"k.h\"\n#endif\n\
                     #ifndef OWN_NS\n#include \"k.h\"\n#endif\n";
/// A group that only the new name enters; it holds a comment.
const TURNS: &str = "#if __has_include(DEP_S(dep/y/OWN_NS.h))\n#include \"k.h\"\n#endif\n";
const CAUSE: &str = "ownership/skipped-group-reads-owned-macro";

/// Six readers. `u0` asks only a macro of its command line, and the two openers
/// of `u1` stay. One opener turns in each of the others: in a header for `u2`,
/// in the unit itself for `u3`, by a moved line for `u4` and by an `#include`
/// that the change wrote for `u5`. The answer is the front-end runs of each,
/// and how many the report counts as verified, as different and as not to be
/// compared.
/// `touch`: the before image is written again after the map.
fn readers(std: &str, touch: bool) -> (Vec<u64>, [u64; 3]) {
    let f = Fixture::new(&format!("wp710-turned-{std}-{touch}"));
    f.write("s/own/t.h", OWN);
    f.write("post/own/t.h", &OWN.replace("old", "fresh"));
    f.both("dep/stays.h", &format!("{HEAD}{STAYS}"));
    f.both("dep/turns.h", &format!("{HEAD}{STAYS}{TURNS}"));
    f.both("dep/k.h", "// Nothing.\n");
    f.both("dep/y/fresh::size.h", "");
    let dir = Fixture::text(&f.path("s"));
    let mut entries = Vec::new();
    for (unit, include) in [
        ("u0", "#ifdef SET\n#endif\n#ifdef UNSET\n#endif\n"),
        ("u1", "#include \"dep/stays.h\"\n"),
        ("u2", "#include \"dep/turns.h\"\n"),
    ] {
        let text =
            format!("#include \"own/t.h\"\n{include}int {unit}(old::T* p) {{ return p->v; }}\n");
        f.write(&format!("s/{unit}.cpp"), &text);
        f.write(&format!("post/{unit}.cpp"), &text.replace("old::", "fresh::"));
        entries.push(format!(
            "{{\"directory\": \"{dir}\", \"file\": \"{unit}.cpp\", \
             \"command\": \"clang++ -std={std} -DSET=old -I. -c {unit}.cpp\"}}"
        ));
    }
    let text = format!(
        "#define OWN_NS old::size\nnamespace old {{ struct T {{ int v; }}; }}\n{HEAD}\
         #if __has_include(DEP_S(dep/y/OWN_NS.h))\n#endif\nint u3(old::T* p) {{ return p->v; }}\n"
    )
    .replace("#pragma once\n", "");
    f.write("s/u3.cpp", &text);
    f.write("post/u3.cpp", &text.replace("old", "fresh"));
    entries.push(format!(
        "{{\"directory\": \"{dir}\", \"file\": \"u3.cpp\", \
         \"command\": \"clang++ -std={std} -I. -c u3.cpp\"}}"
    ));
    // `u4`: no macro is edited, but the line that a condition reads moves.
    f.write("s/u4.cpp", "#if __LINE__ == 1\n#endif\nint u4(int v) { return v; }\n");
    f.write("post/u4.cpp", "\n#if __LINE__ == 1\n#endif\nint u4(int v) { return v; }\n");
    // `u5`: the change writes an `#include`, and what that file defines, which
    // it does not edit, turns a group of a read-only header.
    f.both("own/x.h", "#define OWN_X\n");
    f.both("dep/asks.h", "#ifdef OWN_X\n#include \"k.h\"\n#endif\n");
    f.write("s/u5.cpp", "#include \"dep/asks.h\"\nint u5(int v) { return v; }\n");
    let text = "#include \"own/x.h\"\n#include \"dep/asks.h\"\nint u5(int v) { return v; }\n";
    f.write("post/u5.cpp", text);
    for unit in ["u4", "u5"] {
        entries.push(format!(
            "{{\"directory\": \"{dir}\", \"file\": \"{unit}.cpp\", \
             \"command\": \"clang++ -std={std} -I. -c {unit}.cpp\"}}"
        ));
    }
    f.write("cdb.json", &format!("[{}]", entries.join(",")));
    f.write("t.txt", "relocate old => :: fresh\n");
    let plan = f.parse();
    let mut roots = Vec::new();
    let mut args = image(&f, &mut roots);
    let mut declared = args.clone();
    declared.extend(["--owned", "s", "--readonly", "s/dep"]);
    let out = declare(&f, &plan, "t.txt", &declared);
    assert_eq!(out.code(), Some(0), "{std}: {out:?}");
    if touch {
        f.write("s/own/t.h", &format!("{OWN}// More.\n"));
    }
    args.extend(["--declared", "d.decl"]);
    let (out, report) = f.verify_report(&plan, &args);
    let count = |name| get(get(&report, "observers"), name).as_u64().unwrap();
    // Only a turned directive is refused, and by its name. The finding gives
    // the place in the first of the readers.
    let named: Vec<&str> =
        out.stdout.lines().filter_map(|l| l.strip_prefix("cause unsupported ")).collect();
    let observers = if touch { 3 } else { 4 };
    assert_eq!(named.len(), 1, "{std}: {out:?}");
    let refused = format!("{CAUSE} groups 1 observers {observers} ");
    assert!(named[0].starts_with(&refused), "{std}: {out:?}");
    let first = |place: &str| out.stdout.contains(&format!("{place} order "));
    let turned = ["/s/u3.cpp:5:1", "/s/u4.cpp:2:1", "/s/dep/asks.h:1:1"];
    let in_header = !touch && first("/s/dep/turns.h:10:1");
    assert!(in_header || turned.into_iter().any(first), "{std}: {out:?}");
    let record = Fixture::run_record(&out);
    let mut units = f.observers(&plan);
    units.sort_by(|a, b| a.1.cmp(&b.1));
    let runs = |(id, _): (slip_model::Digest, String)| {
        record.jobs.iter().rfind(|job| job.observer == id).unwrap().verify.unwrap().frontend_runs
    };
    let runs = units.into_iter().map(runs).collect();
    (runs, ["verified", "mismatch", "unverifiable"].map(count))
}

/// `u1` is parsed once more for its two openers. The third parse of
/// `u2` to `u5` is the one that every refused reader has, for the places of the report.
#[test]
fn one_more_parse_for_a_reader_whose_directives_the_change_could_turn() {
    for std in ["c++17", "c++20", "c++23"] {
        assert_eq!(readers(std, false), (vec![1, 2, 3, 3, 3, 3], [2, 4, 0]), "{std}");
    }
}

/// The before image no longer reads what the map did: where the change stands
/// is not known, and no reader is accepted, though the openers of `u1` stay and
/// `u0` asks nothing that the change wrote.
#[test]
fn a_before_image_with_other_inputs_than_the_map_is_not_compared() {
    for std in ["c++17", "c++20", "c++23"] {
        assert_eq!(readers(std, true), (vec![3; 6], [0, 3, 3]), "{std}");
    }
}

/// What the map leaves for the readers of [`uncompared`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Map {
    /// A shard of each.
    Whole,
    /// None of the two readers.
    Missing,
    /// The edited header is written again after it.
    Older,
}

/// Two readers that no rule matches, `stays` with a skipped group of a
/// read-only header that reads an edited macro, with one outcome in both
/// images, and `turns` with a directive that the change turns: the after image
/// enters its group. The answer is
/// the verdict of each and whether its shard keeps the cause in section 44.
fn uncompared(std: &str, world: &str, map: Map) -> [(VerdictKind, bool); 2] {
    let f = Fixture::new(&format!("wp710-uncompared-{std}{world}-{map:?}"));
    let text = "#pragma once\n#define OWN_NS old::size\n";
    f.write("s/own/name.h", text);
    f.write("post/own/name.h", &text.replace("old", "fresh"));
    let group = "#ifndef OWN_NS\n#include \"k.h\"\n#endif\n";
    f.both("dep/stays.h", &format!("#pragma once\n{group}"));
    f.both("dep/turns.h", &format!("{HEAD}{TURNS}"));
    f.both("dep/k.h", "// Nothing.\n");
    f.both("dep/y/fresh::size.h", "");
    let used = "namespace old { struct T; }\nint used(old::T* p) { return p != nullptr; }\n";
    f.write("s/used.cpp", used);
    f.write("post/used.cpp", &used.replace("old", "fresh"));
    for unit in ["stays", "turns"] {
        let main = format!("#include \"own/name.h\"\n#include \"dep/{unit}.h\"\nint {unit}();\n");
        f.both(&format!("{unit}.cpp"), &main);
    }
    let dir = Fixture::text(&f.path("s"));
    let entries = ["used", "stays", "turns"].map(|unit| {
        format!(
            "{{\"directory\": \"{dir}\", \"file\": \"{unit}.cpp\", \
             \"command\": \"clang++ -std={std} -I. -c {unit}.cpp\"}}"
        )
    });
    f.write("cdb.json", &format!("[{}]", entries.join(",")));
    f.write("t.txt", "relocate old => :: fresh\n");
    let only: &[&str] = if map == Map::Missing { &["--only", "used.cpp"] } else { &[] };
    let plan = f.parse_with(&[&[world], only].concat());
    let mut roots = Vec::new();
    let mut args = image(&f, &mut roots);
    let mut declared = args.clone();
    declared.extend(["--owned", "s", "--readonly", "s/dep"]);
    let out = declare(&f, &plan, "t.txt", &declared);
    assert_eq!(out.code(), Some(0), "{std} {world} {map:?}: {out:?}");
    if map == Map::Older {
        f.write("s/own/name.h", &format!("{text}// More.\n"));
    }
    args.extend(["--declared", "d.decl"]);
    let (out, report) = f.verify_report(&plan, &args);
    assert_verdict(&out, &report, "not_verified");
    let units = f.observers(&plan);
    ["/stays.cpp", "/turns.cpp"].map(|name| {
        let (id, _) = units.iter().find(|(_, main)| main.ends_with(name)).unwrap();
        let shard = f.shard(&plan, "verify", 0, id).0;
        let kept = shard.ownership_pending.map(|pending| pending.causes);
        let cause = [format!("unsupported {CAUSE}")];
        assert!(kept.as_deref().is_none_or(|causes| causes == cause), "{kept:?}: {out:?}");
        (shard.verdict.unwrap().kind, kept.is_some())
    })
}

/// Section 44 keeps the cause of a reader that is not compared: where a
/// before image is there and is not the map's, in both worlds, and where there
/// is none, for the open world's reason alone. A reader that is compared has
/// the cause of a turned directive in its verdict.
#[test]
fn a_reader_that_is_not_compared_keeps_the_cause_in_section_44() {
    use VerdictKind::{Mismatch, Unverifiable, Verified};
    for std in ["c++20", "c++23"] {
        for (world, open) in [("--closed-world", false), ("--open-world", true)] {
            let run = |map| uncompared(std, world, map);
            let said = format!("{std} {world}");
            assert_eq!(run(Map::Whole), [(Verified, open), (Mismatch, false)], "{said}");
            assert_eq!(run(Map::Missing), [(Unverifiable, open), (Unverifiable, false)], "{said}");
            assert_eq!(run(Map::Older), [(Unverifiable, true); 2], "{said}");
        }
    }
}
