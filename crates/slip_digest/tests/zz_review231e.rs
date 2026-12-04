//! Review 231 e probes (not for merge): G1's deletion. Each case of
//! `ZZ_CASES` (`<name>.raw.cpp`: `// std: X`, `#include "head.h"`, body)
//! is digested as design 231r's model does (image A, image B with `-DB`,
//! `rename n::S::X => h`), with Kiln's verdict on its Nope twin. A
//! `Verified` pair whose clang 19 `-DPROOF -DB` fires is a wrong image.

#![allow(clippy::too_many_lines, missing_docs, dead_code, reason = "probe")]

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;

use cases::{Case, HEAD, Nope};
use head231r::{SPEC_MISS, pair};
use slip_kiln::snippet::{Extra, Snippet, parse_with};
use slip_model::verdict::VerdictKind;

fn twin_errors(body: &str, std: &str, files: &[(&str, &str)]) -> u32 {
    let main = format!("#include \"head.h\"\n{}", body.replace("::X", "::Nope"));
    let tw: Vec<(String, String)> =
        files.iter().map(|(p, t)| ((*p).to_owned(), t.replace("::X", "::Nope"))).collect();
    let mut all: Vec<(&str, &str)> = vec![("head.h", HEAD), ("main.cpp", &main)];
    all.extend(tw.iter().map(|(p, t)| (p.as_str(), t.as_str())));
    let snippet = Snippet { files: &all, main: "main.cpp", include: &[""], std };
    parse_with(&snippet, &Extra::default(), |p| p.errors).expect("front end runs")
}

fn report(name: &str, case: &Case<'_>) -> bool {
    let p = pair(case);
    let tw = twin_errors(case.body, case.std, case.files);
    let flag = if p.verdict == VerdictKind::Verified { "  <== VERIFIED" } else { "" };
    println!(
        "PROBE {name}: x_rows={} misses={} verdict={:?} miss@order={} twin_errors={tw}{flag}\n   pre {:?}\n   post {:?}",
        p.facts.x_rows,
        p.facts.misses,
        p.verdict,
        p.order_has(SPEC_MISS),
        p.pre_causes,
        p.post_causes
    );
    p.verdict == VerdictKind::Verified
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

#[test]
fn zz_review231e_dir() {
    let Ok(dir) = std::env::var("ZZ_CASES") else { return };
    let filter = std::env::var("ZZ_FILTER").ok();
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .expect("dir")
        .filter_map(|e| {
            let n = e.ok()?.file_name().into_string().ok()?;
            n.strip_suffix(".raw.cpp").map(str::to_owned)
        })
        .collect();
    names.sort();
    let mut bad = Vec::new();
    let mut n = 0;
    for name in &names {
        if filter.as_ref().is_some_and(|f| !name.contains(f.as_str())) {
            continue;
        }
        let text = std::fs::read_to_string(format!("{dir}/{name}.raw.cpp")).expect("read");
        let mut lines = text.splitn(3, '\n');
        let std = lines.next().unwrap().trim_start_matches("// std: ").trim().to_owned();
        let inc = lines.next().unwrap();
        assert_eq!(inc, "#include \"head.h\"", "{name}");
        let body = leak(lines.next().unwrap_or("").to_owned());
        let std = leak(std);
        let case = Case { std, ..Case::new("probe", "", Nope::Rejects, body) };
        n += 1;
        match std::panic::catch_unwind(|| report(name, &case)) {
            Ok(true) => bad.push(name.clone()),
            Ok(false) => {}
            Err(_) => println!("PROBE {name}: PANIC (parse error?)"),
        }
    }
    println!("CASES {n} VERIFIED: {bad:?}");
}

const LIB: &str = "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n";

/// e23: the alias template in a read-only dependency header, used in the
/// owned file; and in an owned other header.
#[test]
fn zz_review231e_read_only() {
    for ro in [true, false] {
        let case = Case {
            files: &[("lib.h", LIB)],
            read_only: if ro { &["lib.h"] } else { &[] },
            ..Case::new("probe", "", Nope::Rejects, "#include \"lib.h\"\nGA3 g{n::S{}};\n")
        };
        report(if ro { "e23_read_only_lib" } else { "e23_owned_lib" }, &case);
        let case2 = Case {
            files: &[("lib.h", LIB)],
            read_only: if ro { &["lib.h"] } else { &[] },
            ..Case::new(
                "probe",
                "",
                Nope::Rejects,
                "#include \"lib.h\"\ntemplate <class U> void f(U u) { GA3 g{u}; (void)g; }\ntemplate void f(n::S);\n",
            )
        };
        report(if ro { "e23b_read_only_lib_tmpl" } else { "e23b_owned_lib_tmpl" }, &case2);
    }
}

/// Every in-tree set, with its verdict now.
#[test]
fn zz_review231e_sets() {
    use cases::{
        ALIAS_CONTROLS, ALIAS_CTAD, ALIAS_CTAD_SITES, ALIAS_CTAD_VARIANTS, ALIAS_DEFAULT,
        ALIAS_DEFAULT_CONTROLS, FRAMES, K7, K7_CONTROLS, K7_PARTIAL, MISSES, PARTIAL,
    };
    for (set, cs) in [
        ("MISSES", MISSES),
        ("ALIAS_CTAD", ALIAS_CTAD),
        ("SITES", ALIAS_CTAD_SITES),
        ("VARIANTS", ALIAS_CTAD_VARIANTS),
        ("CONTROLS", ALIAS_CONTROLS),
        ("K7", K7),
        ("K7_PARTIAL", K7_PARTIAL),
        ("K7_CONTROLS", K7_CONTROLS),
        ("PARTIAL", PARTIAL),
        ("ALIAS_DEFAULT", ALIAS_DEFAULT),
        ("ALIAS_DEFAULT_CONTROLS", ALIAS_DEFAULT_CONTROLS),
        ("FRAMES", FRAMES),
    ] {
        for c in cs {
            let p = pair(c);
            println!(
                "STATE {set} {}: {:?} rows={} misses={} miss@order={} pre={:?}",
                c.name,
                p.verdict,
                p.facts.x_rows,
                p.facts.misses,
                p.order_has(SPEC_MISS),
                p.pre_causes
            );
        }
    }
}
