//! Review of WP-295 (zz probes): whole-pipeline shapes.
mod common;
use common::migrate_driver::run_inline_case;
use slip_model::migrate::MigrateRule;

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn show(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) {
    match run_inline_case(tag, rule(), policy, files, &[], "accepted", &[], Some(obs)) {
        Ok(r) => {
            let st = r.edit_set.as_ref().map(|e| e.state.name().to_owned());
            eprintln!("ZZP {tag}: state={st:?} fold_error={:?}", r.fold_error);
            for l in &r.rendered_refusals {
                eprintln!("ZZP {tag}:   {l}");
            }
            for (k, v) in &r.actual_post {
                if r.expected_post.get(k) != Some(v) {
                    eprintln!("ZZP {tag}: post {k}:\n{}", String::from_utf8_lossy(v));
                }
            }
        }
        Err(e) => eprintln!("ZZP {tag}: error {e:?}"),
    }
}

#[test]
fn zz_review295_pipeline_probes() {
    // P13: the pattern's body in a read-only file.
    show(
        "zz295p-p13",
        &[
            ("h.h", "#pragma once\nnamespace legacy { template <class T> struct V { int get(); int k() { return 2; } }; }\n#include \"dep/impl.h\"\n"),
            ("dep/impl.h", "#pragma once\nnamespace legacy { template <class T> int V<T>::get() { return 1; } }\n"),
            ("u.cpp", "#include \"h.h\"\nint f() { legacy::V<int> v; return v.get() + v.k(); }\n"),
        ],
        &[("u.cpp", &[])],
        "",
    );
    // D-A (3): a contested site at global scope (no holder), the found a dependency's:
    // the pins fall back to every mover declaring `f`, `S` (member `f`) included.
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int f(int) { return 0; } }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int f(long) { return 1; } struct S { int f() { return 2; } }; }\n"),
        ("use.h", "#pragma once\ninline int t() { return legacy::f(1); }\n"),
        ("b.cpp", "#include \"own.h\"\n#include \"use.h\"\nint b() { return t(); }\n"),
        ("c.cpp", "#include \"dep/d.h\"\n#include \"own.h\"\n#include \"use.h\"\nint c() { return t(); }\n"),
    ];
    show("zz295p-da3", &files, &[("b.cpp", &[]), ("c.cpp", &[])], "");
}
