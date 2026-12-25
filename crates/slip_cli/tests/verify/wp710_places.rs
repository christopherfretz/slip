//! WP-710: how many places of a run rest on the declaration that no other
//! build exists (`spec/landed/verify/WP-242.md` §3). The number is a line and
//! a member of the report, and no verdict depends on it.

use super::{Fixture, assert_verdict, declare, get, image, u64_at};

const OWN: &str = "#pragma once\n#define OWN_LITE 1\nnamespace old { struct T { int v; }; }\n";
/// An include of an owned file that a macro nobody defines skips.
const INCLUDE: &str = "#pragma once\n#if DEP_USES_OWN\n#include \"../own/t.h\"\n#endif\n\
                       namespace dep { inline int z() { return 1; } }\n";
/// A group that an owned macro skips. Its opener refuses in both worlds
/// (`spec/verify.md` §2.1 rule (2)), so nothing rests on the declaration.
const GROUP: &str = "#pragma once\n#ifndef OWN_LITE\n#include \"k.h\"\n#endif\n\
                     namespace dep { inline int z() { return 1; } }\n";

const CAUSE: &str = "ownership/skipped-group-reads-owned-macro";

/// The place has two readers and counts once.
#[test]
fn slip_verify_counts_the_places_that_rest_on_the_declaration() {
    for std in ["c++17", "c++20", "c++23"] {
        let f = Fixture::new(&format!("wp710-places-{std}"));
        f.write("s/own/t.h", OWN);
        f.write("post/own/t.h", &OWN.replace("old", "fresh"));
        f.both("dep/a.h", INCLUDE);
        f.both("dep/b.h", GROUP);
        f.both("dep/k.h", "#pragma once\n");
        let dir = Fixture::text(&f.path("s"));
        let mut entries = Vec::new();
        for (unit, dep) in [("u1", "a"), ("u2", "a"), ("u3", "b"), ("u4", "b")] {
            let text = format!(
                "#include \"own/t.h\"\n#include \"dep/{dep}.h\"\n\
                 int {unit}(old::T* p) {{ return p->v + dep::z(); }}\n"
            );
            f.write(&format!("s/{unit}.cpp"), &text);
            f.write(&format!("post/{unit}.cpp"), &text.replace("old::", "fresh::"));
            entries.push(format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{unit}.cpp\", \
                 \"command\": \"clang++ -std={std} -c {unit}.cpp\"}}"
            ));
        }
        // An assembler file by its name is no command that was left out
        // (`spec/migrate.md` §1.1), and the verdict does not mention it.
        f.both("x.S", "\t.long 1\n");
        entries.push(format!(
            "{{\"directory\": \"{dir}\", \"file\": \"x.S\", \"command\": \"clang -c x.S\"}}"
        ));
        f.write("cdb.json", &format!("[{}]", entries.join(",")));
        f.write("t.txt", "relocate old => :: fresh\n");
        for (plan, places) in [(f.parse(), Some(1)), (f.parse_open(), None)] {
            let mut roots = Vec::new();
            let mut args = image(&f, &mut roots);
            let mut declared = args.clone();
            declared.extend(["--owned", "s", "--readonly", "s/dep"]);
            let out = declare(&f, &plan, "t.txt", &declared);
            assert_eq!(out.code(), Some(0), "{std}: {out:?}");
            args.extend(["--declared", "d.decl"]);
            let (out, report) = f.verify_report(&plan, &args);
            assert_verdict(&out, &report, "not_verified");
            let said: Vec<_> =
                out.stdout.lines().filter(|l| l.contains("rest on the declaration")).collect();
            let line =
                places.map(|n| format!("closed world: {n} place(s) rest on the declaration"));
            assert_eq!(said, line.iter().collect::<Vec<_>>(), "{std}: {}", out.stdout);
            let at = "agreement.skipped_includes";
            assert_eq!(
                u64_at(&report, &format!("{at}.closed_world_places")),
                places.unwrap_or(0),
                "{std}"
            );
            let [include] = get(&report, &format!("{at}.named")).as_array().unwrap() else {
                panic!("{std}: {report:?}")
            };
            assert_eq!(get(include, "observers").as_u64(), Some(2), "{std}");
            // The group alone stops its two readers, the open world the others too.
            assert!(out.stdout.contains(CAUSE), "{std}: {}", out.stdout);
            let refused = if places.is_some() { 2 } else { 4 };
            assert_eq!(u64_at(&report, "observers.mismatch"), refused, "{std}: {}", out.stdout);
            let world = if places.is_some() { "closed" } else { "open" };
            assert_eq!(get(&report, "world").as_str(), Some(world), "{std}");
            assert!(!out.stdout.contains("x.S") && !out.stderr.contains("x.S"), "{std}: {out:?}");
        }
    }
}
