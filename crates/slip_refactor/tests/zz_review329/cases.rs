//! Review-329 probes (zz): WP-328 + WP-329 retained declarators in W1-wrapped TUs.
use super::{
    case_exits, clang_image_exit, converge, engine, engine_text, link_pair_dirs, one,
    pair_verify, test_root, verify_target,
};

const BOX: &str = "template<class T> struct Box { T value; };\n";

/// Runs a case end to end and asserts the WA invariant: verify never accepts an
/// image clang rejects or whose program exit differs from the pre image's.
fn probe(tag: &str, files: &[(&str, &str)], policy: &str) -> (bool, Option<bool>, String) {
    let done = converge(tag, files, &one("main.cpp"), policy);
    let run = engine(&done);
    let exits = case_exits(&done, &["main.cpp"]);
    let mut texts = String::new();
    for (rel, _) in files {
        texts.push_str(&format!("--- {rel}\n{}\n", engine_text(&done, rel)));
    }
    eprintln!(
        "PROBE {tag}: accepted={} edited={} clang_ok={} verified={:?} pin_none={} exits={exits:?}\n\
         refusals={:?}\n{}\n{texts}",
        run.accepted,
        run.edited,
        run.clang_ok,
        run.verified,
        run.pin_none,
        run.refusals,
        done.summary()
    );
    if let Some(shared) = &run.shared {
        eprintln!("PROBE {tag} verify outcome: {:?}", shared.outcome);
    }
    if run.verified == Some(true) {
        assert!(run.clang_ok, "WA {tag}: verify accepted a clang-rejected image");
        assert_eq!(exits.0, exits.1, "WA {tag}: verify accepted an image whose exit changed");
    }
    assert_eq!(exits.0, Some(0), "{tag}: the pre image must run with exit 0");
    (run.clang_ok, run.verified, texts)
}

#[test]
fn zz_r329_c1_mixed_interleaved() {
    let header = format!(
        "#pragma once\n{BOX}namespace legacy {{\nint outside() {{ return 0; }}\nnamespace vfs {{\n\
int moving() {{ return 1; }}\nBox<int> f();\nint moving2() {{ return 2; }}\nBox<int> g();\n\
int moving3() {{ return 3; }}\n}}\n}}\n"
    );
    let main = "#include \"lookup.h\"
using namespace legacy;
Box<int> vfs::f() { return {7}; }
Box<int> vfs::g() { return {vfs::moving() + vfs::moving2()}; }
int main() { return vfs::f().value - 7 + vfs::g().value - 3 + outside() + vfs::moving3() - 3; }
";
    probe(
        "zz_r329_c1",
        &[("main.cpp", main), ("lookup.h", &header)],
        "stay legacy::vfs::f\nstay legacy::vfs::g",
    );
}

#[test]
fn zz_r329_c2_nested_chain() {
    let header = format!(
        "#pragma once\n{BOX}namespace legacy {{\nint keep() {{ return 0; }}\nnamespace a {{ namespace b {{\n\
int m() {{ return 0; }}\nBox<int> f();\nint m2() {{ return 0; }}\n}} }}\n}}\n"
    );
    let main = "#include \"lookup.h\"
using namespace legacy;
Box<int> a::b::f() { return {7 + a::b::m()}; }
int main() { return a::b::f().value - 7 + keep() + a::b::m2(); }
";
    probe(
        "zz_r329_c2",
        &[("main.cpp", main), ("lookup.h", &header)],
        "stay legacy::a::b::f\nstay legacy::keep",
    );
}

#[test]
fn zz_r329_c3_same_offset_lead_with_declarator() {
    let main = format!(
        "{BOX}namespace legacy {{
namespace vfs {{ int moving() {{ return 0; }} }}
using namespace legacy::vfs;namespace vfs {{ Box<int> f(); }}
int other() {{ return moving(); }}
}}
using namespace legacy;
Box<int> vfs::f() {{ return {{7}}; }}
int main() {{ return vfs::f().value - 7 + legacy::other(); }}
"
    );
    probe("zz_r329_c3", &[("main.cpp", &main)], "stay legacy::vfs::f");
}

#[test]
fn zz_r329_c3b_same_offset_trail() {
    let main = format!(
        "{BOX}namespace legacy {{
namespace vfs {{ int moving() {{ return 0; }} Box<int> f(); }}
int staying() {{ return 0; }}using namespace legacy::vfs;
int other() {{ return moving(); }}
}}
using namespace legacy;
Box<int> vfs::f() {{ return {{7}}; }}
int main() {{ return vfs::f().value - 7 + legacy::staying() + legacy::other(); }}
"
    );
    probe("zz_r329_c3b", &[("main.cpp", &main)], "stay legacy::staying\nstay legacy::vfs::f");
}

#[test]
fn zz_r329_c4_class_return_and_variable_fuse() {
    let header = "#pragma once
struct R { int v; };
namespace legacy {
int outside() { return 0; }
namespace vfs {
int moving() { return 0; }
R f();
extern R r;
int moving2() { return 0; }
}
}
";
    let main = "#include \"lookup.h\"
using namespace legacy;
R vfs::f() { return {7}; }
R vfs::r{5};
int main() { return vfs::f().v - 7 + vfs::r.v - 5 + outside() + vfs::moving() + vfs::moving2(); }
";
    probe(
        "zz_r329_c4",
        &[("main.cpp", main), ("lookup.h", header)],
        "stay legacy::vfs::f\nstay legacy::vfs::r",
    );
}

#[test]
fn zz_r329_c5_overload_split_across_segments() {
    let header = format!(
        "#pragma once\n{BOX}namespace legacy {{\nint outside() {{ return 0; }}\nnamespace vfs {{\n\
int moving() {{ return 0; }}\nBox<int> over(int);\nint moving2() {{ return 0; }}\nBox<int> over(long);\n}}\n}}\n"
    );
    let main = "#include \"lookup.h\"
using namespace legacy;
Box<int> vfs::over(int) { return {1}; }
Box<int> vfs::over(long) { return {2}; }
int main() { return vfs::over(1).value - 1 + vfs::over(1L).value - 2 + outside() + vfs::moving() + vfs::moving2(); }
";
    probe(
        "zz_r329_c5",
        &[("main.cpp", main), ("lookup.h", &header)],
        "stay legacy::vfs::over(int)",
    );
}

#[test]
fn zz_r329_c6_using_decl_and_directive_in_segment() {
    let header = format!(
        "#pragma once\n{BOX}namespace legacy {{\nint helper() {{ return 3; }}\nint outside() {{ return 0; }}\n\
namespace vfs {{\nint moving() {{ return 0; }}\nBox<int> f();\nusing legacy::helper;\nusing namespace legacy;\n\
Box<int> g();\nint moving2() {{ return 0; }}\n}}\n}}\n"
    );
    let main = "#include \"lookup.h\"
using namespace legacy;
Box<int> vfs::f() { return {helper() + outside()}; }
Box<int> vfs::g() { return {helper()}; }
int main() { return vfs::f().value - 3 + vfs::g().value - 3 + vfs::moving() + vfs::moving2(); }
";
    probe(
        "zz_r329_c6",
        &[("main.cpp", main), ("lookup.h", &header)],
        "stay legacy::vfs::f\nstay legacy::vfs::g",
    );
}

#[test]
fn zz_r329_c7_adl_into_moved() {
    let header = format!(
        "#pragma once\n{BOX}namespace legacy {{\nint outside() {{ return 0; }}\nnamespace vfs {{\n\
struct T {{ int v; }};\nint touch(T t) {{ return t.v; }}\nBox<int> f();\nint touch(long) {{ return 100; }}\n}}\n}}\n"
    );
    let main = "#include \"lookup.h\"
using namespace legacy;
Box<int> vfs::f() { T t{7}; return {touch(t)}; }
int main() { return vfs::f().value - 7 + outside() + vfs::touch(vfs::T{0}); }
";
    probe(
        "zz_r329_c7",
        &[("main.cpp", main), ("lookup.h", &header)],
        "stay legacy::vfs::f\nstay legacy::vfs::touch(long)",
    );
}

#[test]
fn zz_r329_c8_inline_namespace_in_chain() {
    let header = format!(
        "#pragma once\n{BOX}namespace legacy {{\nint outside() {{ return 0; }}\ninline namespace v1 {{ namespace vfs {{\n\
int moving() {{ return 0; }}\nBox<int> f();\nint moving2() {{ return 0; }}\n}} }}\n}}\n"
    );
    let main = "#include \"lookup.h\"
using namespace legacy;
Box<int> vfs::f() { return {7}; }
int main() { return vfs::f().value - 7 + outside() + vfs::moving() + vfs::moving2(); }
";
    probe(
        "zz_r329_c8",
        &[("main.cpp", main), ("lookup.h", &header)],
        "stay legacy::v1::vfs::f",
    );
}

#[test]
fn zz_r329_c9_attributed_namespace() {
    let header = format!(
        "#pragma once\n{BOX}namespace legacy {{\nint outside() {{ return 0; }}\nnamespace [[gnu::visibility(\"default\")]] vfs {{\n\
int moving() {{ return 0; }}\nBox<int> f();\nint moving2() {{ return 0; }}\n}}\n}}\n"
    );
    let main = "#include \"lookup.h\"
using namespace legacy;
Box<int> vfs::f() { return {7}; }
int main() { return vfs::f().value - 7 + outside() + vfs::moving() + vfs::moving2(); }
";
    probe("zz_r329_c9", &[("main.cpp", main), ("lookup.h", &header)], "stay legacy::vfs::f");
}

#[test]
fn zz_r329_c10_two_wrapped_openings() {
    let a = format!(
        "#pragma once\n{BOX}namespace legacy {{\nint outside() {{ return 0; }}\nnamespace vfs {{\n\
int moving() {{ return 0; }}\nBox<int> f();\nint moving2() {{ return 0; }}\n}}\n}}\n"
    );
    let b = "#pragma once
#include \"a.h\"
namespace legacy {
namespace fs {
int moving() { return 0; }
Box<int> g();
int moving2() { return 0; }
}
}
";
    let main = "#include \"b.h\"
using namespace legacy;
Box<int> vfs::f() { return {7}; }
Box<int> fs::g() { return {8}; }
int main() { return vfs::f().value - 7 + fs::g().value - 8 + outside() + vfs::moving() + fs::moving2(); }
";
    probe(
        "zz_r329_c10",
        &[("main.cpp", main), ("a.h", &a), ("b.h", b)],
        "stay legacy::vfs::f\nstay legacy::fs::g",
    );
}

/// Wrong-image twins of c1's engine image: verify must reject each.
#[test]
fn zz_r329_twins() {
    let header = format!(
        "#pragma once\n{BOX}namespace legacy {{\nint outside() {{ return 0; }}\nnamespace vfs {{\n\
int moving() {{ return 1; }}\nBox<int> f();\nint over(int) {{ return 1; }}\nint moving2() {{ return 2; }}\nint over(long) {{ return 2; }}\n}}\n}}\n"
    );
    let main = "#include \"lookup.h\"
using namespace legacy;
Box<int> vfs::f() { return {7 + vfs::over(1)}; }
int main() { return vfs::f().value - 8 + outside() + vfs::moving() - 1; }
";
    let files = [("main.cpp", main), ("lookup.h", header.as_str())];
    let policy = "stay legacy::vfs::f\nstay legacy::vfs::over(int)";
    let (_, verified, texts) = probe("zz_r329_twins_base", &files, policy);
    eprintln!("twins base verified={verified:?}");
    let done = converge("zz_r329_twins_base2", &files, &one("main.cpp"), policy);
    let image_main = engine_text(&done, "main.cpp");
    let image_header = engine_text(&done, "lookup.h");
    let _ = texts;
    let root = test_root("zz_r329_twins");
    let mut twins: Vec<(&str, String, String)> = Vec::new();
    if let Some(at) = image_main.find("Box<int> legacy::vfs::f()") {
        let mut m = image_main.clone();
        m.replace_range(at..at + "Box<int> legacy::vfs::f()".len(), "Box<int> vfs::f()");
        twins.push(("ambiguous", m, image_header.clone()));
    }
    twins.push(("body", image_main.replacen("7 +", "8 +", 1), image_header.clone()));
    // Rebind: the stayer's over(int) call goes to the mover over(long) by a cast.
    twins.push((
        "rebound",
        image_main.replacen("vfs::over(1)", "::acme::vfs::over(1)", 1),
        image_header.clone(),
    ));
    for (tag, m, h) in &twins {
        let ttag = format!("zz_r329_twin_{tag}");
        let post = [("main.cpp", m.as_str()), ("lookup.h", h.as_str())];
        let pair = (ttag.as_str(), &files[..], &post[..], &["main.cpp"][..]);
        let (pre, post_dir) = link_pair_dirs(&root, &pair);
        let obs = one("main.cpp");
        let c0 = clang_image_exit(&pre, &root.join(format!("{tag}_pre_obj")), &obs);
        let c1 = clang_image_exit(&post_dir, &root.join(format!("{tag}_post_obj")), &obs);
        let outcome = pair_verify(&root, &ttag, &["main.cpp"], policy);
        eprintln!("TWIN {tag}: clang pre={c0:?} post={c1:?} verify={outcome:?}\n{m}");
        if verify_target() {
            assert!(
                !matches!(outcome, Some(super::verify_cli::Outcome::Verified)),
                "WA twin {tag} verified"
            );
        }
    }
}

/// Q3: a wrapped TU that also has a refused opening (macro-written) and a
/// `void` retained declarator whose rooted spelling cannot glue. Reports the
/// stay set so the paired-mover over-pin is visible against the control.
fn q3_case(tag: &str, with_refused: bool) -> super::Done {
    let header = "#pragma once
namespace legacy {
int outside() { return 0; }
namespace sys {
int moving() { return 0; }
void run();
int moving2() { return 0; }
}
}
";
    let other = "#pragma once
#define OPEN_LEGACY namespace legacy {
OPEN_LEGACY
int formatv() { return 0; }
}
";
    let other_plain = "#pragma once
namespace legacy {
int formatv() { return 0; }
}
";
    let main = "#include \"lookup.h\"
#include \"other.h\"
using namespace legacy;
void sys::run() {}
int main() { sys::run(); return outside() + sys::moving() + sys::moving2() + formatv(); }
";
    let files = [
        ("main.cpp", main),
        ("lookup.h", header),
        ("other.h", if with_refused { other } else { other_plain }),
    ];
    let policy = "stay legacy::sys::run";
    probe(tag, &files, policy);
    let done = converge(&format!("{tag}_again"), &files, &one("main.cpp"), policy);
    eprintln!(
        "Q3 {tag}: rounds={} stays outside={} formatv={} moving={} moving2={}\n{}",
        done.rounds.len(),
        done.stays("legacy::outside()"),
        done.stays("legacy::formatv()"),
        done.stays("legacy::sys::moving()"),
        done.stays("legacy::sys::moving2()"),
        done.summary()
    );
    done
}

#[test]
fn zz_r329_q3_refused_opening_overpins() {
    let control = q3_case("zz_r329_q3_ctl", false);
    let refused = q3_case("zz_r329_q3_ref", true);
    // The refused opening's own cure is formatv; the paired movers outside and
    // sys::moving* need not stay for a `void` declarator.
    assert_eq!(
        refused.stays("legacy::outside()"),
        control.stays("legacy::outside()"),
        "guard wider than its case: the refused opening's round pinned paired movers"
    );
}

/// Same-offset lead with a paired directive and a retained declarator query in
/// the same TU (the at_boundary payload is used end to end).
#[test]
fn zz_r329_c3c_same_offset_pair_with_declarator() {
    let main = format!(
        "{BOX}namespace legacy {{
namespace vfs {{
int moving() {{ return 0; }}
int staying() {{ return 0; }}
}}
using namespace legacy::vfs;namespace r {{ Box<int> read(); }}
int other() {{ return moving() + staying(); }}
}}
using namespace legacy;
Box<int> r::read() {{ return {{7}}; }}
int main() {{ return r::read().value - 7 + legacy::other(); }}
"
    );
    probe(
        "zz_r329_c3c",
        &[("main.cpp", &main)],
        "stay legacy::r::read\nstay legacy::vfs::staying",
    );
}

/// Same-offset U1 pair at a W1 lead in the root, plus a retained declarator
/// query in the same TU: the session payload carries `at_boundary`.
#[test]
fn zz_r329_c3d_same_offset_pair_in_session() {
    let main = format!(
        "{BOX}namespace legacy {{
int outside() {{ return 0; }}
namespace vfs {{
int moving() {{ return 0; }}
int staying() {{ return 0; }}
Box<int> g();
}}
using namespace legacy::vfs;int read() {{ return moving() + staying(); }}
int other() {{ return moving() + staying(); }}
}}
using namespace legacy;
Box<int> vfs::g() {{ return {{7}}; }}
int main() {{ return vfs::g().value - 7 + legacy::read() + legacy::other() + outside(); }}
"
    );
    probe(
        "zz_r329_c3d",
        &[("main.cpp", &main)],
        "stay legacy::read\nstay legacy::vfs::staying\nstay legacy::vfs::g",
    );
}

/// Nested chain with a root-level mover so U1 pairs the global directive.
#[test]
fn zz_r329_c2b_nested_chain_with_pair() {
    let header = format!(
        "#pragma once\n{BOX}namespace legacy {{\nint outside() {{ return 0; }}\nnamespace a {{ namespace b {{\n\
int m() {{ return 0; }}\nBox<int> f();\nint m2() {{ return 0; }}\n}} }}\n}}\n"
    );
    let main = "#include \"lookup.h\"
using namespace legacy;
Box<int> a::b::f() { return {7 + a::b::m()}; }
int main() { return a::b::f().value - 7 + outside() + a::b::m2(); }
";
    probe("zz_r329_c2b", &[("main.cpp", main), ("lookup.h", &header)], "stay legacy::a::b::f");
}
