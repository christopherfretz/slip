//! Probes for WP-571 (review-409): published images whose declaration and
//! definition end in different namespaces, and a correct image that is
//! not published any more.
use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::*;

const OPEN: &str = "#define OPEN namespace legacy\n";
const LADDERS: &[&str] = &["--site-ladders"];

/// Migrate with ladders, link the sources and the published image, and
/// return the exit codes (`None`: it does not link), summary and patch.
fn migrate(tag: &str, main: &str, extra: &[(&str, &str)]) -> ([Option<i32>; 2], Value, String) {
    let root = test_root(tag);
    let summary = run_configured(&root, "5", main, "", extra, LADDERS, |_| {});
    let src = root.join("src");
    let units = extra.iter().map(|(path, _)| *path).chain(["m.cpp"]);
    let units: Vec<_> = units.filter(|p| p.ends_with(".cpp")).collect();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let published = (!patch.is_empty()).then(|| root.join("vfs.json"));
    let codes = [None, published].map(|vfs| {
        let mut clang = oracle::oracle().link();
        clang.arg("-std=c++20").arg(format!("-I{}", src.display()));
        if let Some(vfs) = vfs {
            clang.arg("-ivfsoverlay").arg(vfs);
        }
        let out = clang.args(units.iter().map(|u| src.join(u))).arg("-o").arg(root.join("prog"));
        let out = out.output().unwrap();
        out.status
            .success()
            .then(|| proc::program(root.join("prog")).status().unwrap().code().unwrap())
    });
    (codes, summary, patch)
}

/// Another file's entity with the same TU-local key stays, so the key is in
/// `Declared.kept` and the declaration `m.cpp` leaves behind has no
/// `direct` row. The image is published and does not link.
#[test]
fn zz_wp571_a_local_split_beside_a_stayer_of_the_same_key() {
    let main = format!(
        "{OPEN}#define BOTH(N) OPEN {{ namespace {{ int f(); }} }} \
         namespace N {{ namespace {{ int f() {{ return 3; }} }} }}\nBOTH(legacy)\n\
         namespace legacy {{ int go() {{ return f(); }} }}\nint g();\n\
         int main() {{ return legacy::go() - 2 - g(); }}\n"
    );
    let twin = "#define T(N) namespace N { namespace { int f() { return 1; } } }\nT(legacy)\n\
                int g() { return legacy::f(); }\n";
    let (codes, summary, patch) = migrate("zz-wp571-local", &main, &[("b.cpp", twin)]);
    assert_eq!(codes[0], Some(0));
    assert_eq!(codes[1], Some(0), "the published image does not link\n{patch}\n{summary:?}");
}

/// The same through one shared header, invoked with different arguments.
#[test]
fn zz_wp571_a_local_split_through_a_shared_header() {
    let header = "#pragma once\n#define OPEN namespace legacy\n#define BOTH(N) OPEN { namespace { \
                  int f(); } } namespace N { namespace { int f() { return 3; } } }\n";
    let main = "#include \"h.h\"\nBOTH(legacy)\nnamespace legacy { int go() { return f(); } }\n\
                int g();\nint main() { return legacy::go() - 3 - g(); }\n";
    let twin = "#include \"h.h\"\n#define T(N) namespace N { namespace { int f() { return 0; } } }\n\
                T(legacy)\nint g() { return legacy::f(); }\n";
    let extra = [("b.cpp", twin), ("h.h", header)];
    let (codes, summary, patch) = migrate("zz-wp571-local-header", main, &extra);
    assert_eq!(codes[0], Some(0));
    assert_eq!(codes[1], Some(0), "the published image does not link\n{patch}\n{summary:?}");
}

/// A function with C language linkage is one entity whatever namespace
/// declares it, so the image links. Its two declarations still end in
/// different namespaces, and the summary reports `f` as moved.
#[test]
fn zz_wp571_a_c_linkage_function_split_by_the_same_macro() {
    let main = format!(
        "{OPEN}#define BOTH(N) OPEN {{ extern \"C\" int f(); }} \
         namespace N {{ extern \"C\" int f() {{ return 3; }} }}\nBOTH(legacy)\n"
    );
    let user =
        "namespace legacy { extern \"C\" int f(); }\nint main() { return legacy::f() - 3; }\n";
    let (codes, summary, patch) = migrate("zz-wp571-c", &main, &[("b.cpp", user)]);
    assert_eq!(codes, [Some(0); 2]);
    let split = patch.contains("+#define OPEN namespace acme") && !patch.contains("+BOTH(acme)");
    assert!(!split, "f is declared in acme and defined in legacy\n{patch}\n{summary:?}");
}

/// Main publishes this image. Nothing in it is split: 90 enumerators stay
/// behind a stringized `using enum`, more than a reader lists.
#[test]
fn zz_wp571_more_stale_stayers_than_a_reader_lists() {
    let names: Vec<_> = (0..90).map(|n| format!("e{n}")).collect();
    let main = format!(
        "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;\n\
         namespace legacy {{ enum class E {{ {} }}; int go() {{ return 3; }} }}\n\
         WRAP(namespace legacy {{ using enum E; }})\n\
         int main() {{ return legacy::go() - 3 + int(legacy::e0); }}\n",
        names.join(", ")
    );
    let (codes, summary, patch) = migrate("zz-wp571-unlisted", &main, &[]);
    assert_eq!(codes, [Some(0); 2]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(patch.contains("acme::go()"), "{patch}");
    assert!(rows(&summary, "refutations").is_empty());
}

/// The gate pins `hv` and the next image is published. `look` then finds
/// the generic overload, because the pinned `hv` is not in `acme`. Main
/// publishes the split image of this program, which does not link.
#[test]
fn zz_wp571_a_pinned_split_must_not_change_an_instantiation() {
    let main = format!(
        "{OPEN}namespace legacy {{ struct N {{ int n; }}; template<class T> int hv(T) {{ return 9; }} \
         template<class T> int look(T t) {{ return hv(t); }} }}\n\
         #define BOTH(M) OPEN {{ int hv(N); }} namespace M {{ int hv(N a) {{ return a.n; }} }}\n\
         BOTH(legacy)\nint main() {{ return legacy::look(legacy::N{{3}}) - 3; }}\n"
    );
    let (codes, summary, patch) = migrate("zz-wp571-forwarder", &main, &[]);
    assert_eq!(codes, [Some(0); 2], "{patch}\n{summary:?}");
}
