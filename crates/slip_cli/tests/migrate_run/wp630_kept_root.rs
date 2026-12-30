//! WP-630 (`docs/wp/WP-630.md`): programs whose read-only dependency keeps a part of
//! `legacy`, each with its end at this pin. Kiln `93c1f65b6` ends the same way. The
//! values are those of GCC 13, GCC 14 and Clang. The two programs of this kind that end
//! wrong are in `wp630_flipped_value.rs`
//! (`wp630_a_lost_attempt_that_changes_the_order_of_start_up_is_refused`).
use super::built::with_linker;
use super::wp463_ladders;
use super::wp584_compilers::code_at;
use super::wp630_kiln_pin::{ENGINE, LADDERS, LADDERS_20, rejected};
use super::wp630_known_base::both_gcc;
use super::wp636_stays::lost;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];

/// A run over all `.cpp` of `files`: patch, verify's report, summary, and the values of
/// `a.cpp` before the edit and of its image, one for each compiler, Clang last.
fn migrated(
    others: &[oracle::Subject],
    tag: &str,
    standard: &str,
    options: &[&str],
    files: &[(&str, &str)],
) -> (String, Value, Value, Vec<Vec<i32>>) {
    let root = test_root(&format!("wp630-{tag}"));
    let values = std::cell::RefCell::new(Vec::new());
    let units: Vec<_> = files
        .iter()
        .map(|(path, _)| *path)
        .filter(|path| Path::new(path).extension().is_some_and(|e| e == "cpp"))
        .collect();
    let run = |main: &Path, vfs: Option<&Path>| {
        let mut row: Vec<_> = others
            .iter()
            .map(|gcc| code_at(standard, &root, with_linker(gcc), main).unwrap())
            .collect();
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={standard}")).arg("-I").arg(root.join("src"));
        if let Some(vfs) = vfs {
            clang.arg("-ivfsoverlay").arg(vfs);
        }
        let program = root.join("program");
        let main = if vfs.is_some() { root.join("src/a.cpp") } else { main.to_owned() };
        let output = clang.arg(main).arg("-o").arg(&program).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        row.push(proc::program(program).status().unwrap().code().unwrap());
        values.borrow_mut().push(row);
    };
    let (patch, report, summary) = wp343_run_standard(
        &root,
        tag,
        standard,
        files,
        &units,
        false,
        None,
        options,
        &|src, vfs| {
            run(&src.join("a.cpp"), None);
            if !vfs.exists() {
                return;
            }
            // GCC has no overlay. It reads a copy of the files that the run changed, and
            // finds the headers of the dependency in `src`.
            let image = root.join("image");
            fs::create_dir_all(&image).unwrap();
            for (path, _) in files.iter().filter(|(path, _)| !path.starts_with("dep/")) {
                fs::copy(src.join(path), image.join(path)).unwrap();
            }
            let overlay = json::parse(&fs::read(vfs).unwrap()).unwrap();
            let roots = get_field(&overlay, "roots").and_then(Value::as_array).unwrap();
            for entry in roots
                .iter()
                .flat_map(|dir| get_field(dir, "contents").and_then(Value::as_array).unwrap())
            {
                let contents = get_str(entry, "external-contents").unwrap();
                fs::copy(contents, image.join(get_str(entry, "name").unwrap())).unwrap();
            }
            run(&image.join("a.cpp"), Some(vfs));
        },
    );
    (patch, report, summary, values.into_inner())
}

/// `legacy` keeps the insertion operators, and the template takes every right operand.
const STREAM: &str = r"#pragma once
#include <type_traits>
#include <utility>
namespace legacy {
struct raw_stream { int n = 0; };
inline raw_stream &operator<<(raw_stream &s, int v) { s.n += v; return s; }
template <typename S, typename T>
std::enable_if_t<!std::is_reference_v<S> && std::is_base_of_v<raw_stream, S>, S &&> operator<<(S &&s, const T &v) {
  s << v;
  return std::move(s);
}
";

/// A trait that looks for the first printer whose `print` is well formed. `Info` has none
/// but the fallback, which adds 40. `CALL` stands for what the first printer inserts.
const KIT: &str = r"#pragma once
#include <utility>
namespace kit {
struct sink { int n = 0; };
struct blocker {};
void operator<<(blocker, blocker);
struct stream_printer {
  template <class T> static auto print(const T &v, sink *s) -> decltype((void)(*s << CALL)) { *s << CALL; }
};
struct fallback_printer {
  template <class T> static void print(const T &, sink *s) { s->n += 40; }
};
template <class T, class E, class P, class... Ps> struct find_first : find_first<T, E, Ps...> {};
template <class T, class P, class... Ps>
struct find_first<T, decltype(P::print(std::declval<const T &>(), nullptr)), P, Ps...> { using type = P; };
template <class T> int show(const T &v) {
  sink s;
  find_first<T, void, stream_printer, fallback_printer>::type::print(v, &s);
  return s.n;
}
}
";

/// The trait tries the operator of `legacy` for `legacy::Info`. The attempt fails, and
/// after the move there is none. The image is right, 40 before and after, and `verify`
/// said `verified` until Kiln WP-5745, as the attempt had an account of all that it looked
/// up. It has none since then, so the three rows that differ reject the image: an attempt
/// of the dependency's operator, of the trait, and of `std::enable_if_t`. By the records no
/// mode publishes anything, with or without `--judge-rounds`. The engine asks the compiler,
/// which emits the same for the reader, and that decides about the rows (WP-799).
#[test]
fn wp802_a_trait_whose_failed_attempt_vanishes_is_published() {
    let _back_out = back_out::back_out();
    let gcc = both_gcc();
    let (dependency, kit) = (format!("{STREAM}}}\n"), KIT.replace("CALL", "v"));
    let files = [
        (
            "a.cpp",
            "#include \"dep/d.h\"\n#include \"dep/kit.h\"\n#include \"a.h\"\n\
             int main() { return kit::show(legacy::Info{3}); }\n",
        ),
        ("a.h", "#pragma once\nnamespace legacy {\nstruct Info {\nint v;\n};\n}\n"),
        ("dep/d.h", dependency.as_str()),
        ("dep/kit.h", &kit),
    ];
    for standard in STANDARDS {
        for (mode, options) in [
            ("engine", &["--judged-control"][..]),
            ("engine-40", ENGINE),
            ("ladders", LADDERS),
            ("ladders-20", LADDERS_20),
            ("ordinary", &[]),
        ] {
            let tag = format!("vanished-attempt-{mode}-{standard}");
            let records: &[&str] = if mode == "ordinary" { &[] } else { &["--records-only"] };
            let options = [options, records].concat();
            let (patch, _, summary, values) = migrated(&gcc, &tag, standard, &options, &files);
            let why: &[_] = match mode {
                "ordinary" => &["verify_rejected"],
                _ => &["finding: DerivedChanged"; 3],
            };
            assert_eq!(lost(&tag, &summary, &patch), why, "{tag}");
            assert_eq!(values[0], vec![40; gcc.len() + 1], "{tag}");
        }
        // The compiled code decides about the three rows (WP-799).
        for options in [&["--judged-control"][..], ENGINE] {
            let tag = format!("vanished-attempt-compared-{}-{standard}", options.len());
            let (patch, _, summary, values) = migrated(&gcc, &tag, standard, options, &files);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            assert!(patch.contains("+namespace acme {"), "{tag}: {patch}");
            assert_eq!(values, vec![vec![40; gcc.len() + 1]; 2], "{tag}");
        }
    }
}

/// `b.cpp` keeps `legacy::GPU` for a member of the dependency, so the ladders cannot
/// tell what `using namespace GPU;` in `a.cpp` sees. They refuse to edit that one
/// directive (`directive_visibility_unknown`) and move the rest. The directive finds
/// `acme::GPU` through the one that is added before it, and the image is right.
#[test]
fn wp630_a_refused_directive_stays_and_the_rest_moves() {
    let gcc = both_gcc();
    let row = vec![5; gcc.len() + 1];
    let later = |line: &dyn Fn(usize) -> String| (0..9).map(line).collect::<String>();
    let header = format!(
        "#pragma once\nnamespace legacy {{\nnamespace GPU {{\n\
         enum Kind {{ K_NONE, K_ONE, K_TWO }};\nint parse(int);\n{}}}\n}}\n",
        later(&|i| format!("int later{i}(Kind);\n"))
    );
    let main = format!(
        "#include \"dep/d.h\"\n#include \"a.h\"\nusing namespace legacy;\n\
         using namespace GPU;\nnamespace {{\n\
         constexpr GPU::Kind Table[] = {{K_NONE, GPU::K_ONE, K_TWO}};\n}}\n\
         int legacy::GPU::parse(int i) {{ return base(Table[i]); }}\n{}\
         int main() {{ return parse(2) + GPU::parse(1); }}\n",
        later(&|i| format!("int GPU::later{i}(GPU::Kind k) {{ return k; }}\n"))
    );
    let files = [
        ("a.cpp", main.as_str()),
        (
            "b.cpp",
            "#include \"dep/m.h\"\n#include \"a.h\"\n\
             int other() { return legacy::GPU::Meta::m() + legacy::GPU::parse(0); }\n",
        ),
        ("a.h", &header),
        (
            "dep/d.h",
            "#pragma once\nnamespace legacy {\ninline int base(int v) { return v + 1; }\n}\n",
        ),
        (
            "dep/m.h",
            "#pragma once\nnamespace legacy { namespace GPU { namespace Meta {\n\
             inline int m() { return 1; }\n} } }\n",
        ),
    ];
    for standard in STANDARDS {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            let tag = format!("refused-directive-{mode}-{standard}");
            let (patch, report, summary, values) = migrated(&gcc, &tag, standard, options, &files);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            wp343_verified(&tag, &report, &patch);
            let counts = get_field(wp463_ladders::report(&summary), "counts").unwrap();
            assert_eq!(get_u64(counts, "directive_visibility_unknown"), Some(1), "{tag}");
            for line in [
                " using namespace GPU;",
                "+int acme::GPU::parse(int i) { return ::legacy::base(Table[i]); }",
                "+int other() { return legacy::GPU::Meta::m() + acme::GPU::parse(0); }",
            ] {
                assert!(patch.contains(line), "{tag}: {line}: {patch}");
            }
            assert_eq!(values, [row.clone(), row.clone()], "{tag}");
        }
    }
}

/// The printer calls a function with a deduced return type, so the attempt that vanishes
/// does not account for all that it looked up. By the records the engine publishes nothing
/// for that open account in `kit.h`: every mover stays. With the ladders the end is
/// `base_verified` too, because the gate rejects the reader for a definite finding and
/// freezes it, so the base stands. The directives and `sys::host` beside it are not the
/// cause: without them it ends the same way. The compiled code is equal, so with the
/// comparison both publish the move.
#[test]
fn wp630_a_trait_whose_failed_attempt_has_an_open_account_stays() {
    let _back_out = back_out::back_out();
    let gcc = both_gcc();
    let row = vec![43; gcc.len() + 1];
    let printable = "template <class T, class E = void> struct stream_switch {\n\
                     static const T &printable(const T &v) { return v; }\n};\n\
                     template <class T> decltype(auto) printable(const T &v) {\n\
                     return stream_switch<T>::printable(v);\n}\nstruct stream_printer {";
    let kit =
        KIT.replace("CALL", "kit::printable(v)").replace("struct stream_printer {", printable);
    let dependency = format!(
        "{STREAM}struct Ref {{ int n; Ref(int v) : n(v) {{}} }};\n\
         namespace sys {{ int pages(); }}\n}}\n"
    );
    let files = [
        (
            "a.cpp",
            r#"#include "a.h"
#include "dep/kit.h"
using namespace legacy;
static int probe(int *f) { return f[0] + X86::F_B; }
namespace legacy {
namespace sys {
namespace detail {
namespace x86 {
Vendor vendor(int *m) { *m = 1; return Vendor::I; }
}
}
}
}
using namespace legacy::sys::detail::x86;
static void features(unsigned *f) { f[0] = X86::F_B; }
Ref sys::host() {
  int m = 0;
  const Vendor v = vendor(&m);
  if (v == Vendor::U)
    return 9;
  unsigned Features[(X86::F_MAX + 31) / 32] = {0};
  features(Features);
  return Features[0] + sizeof(Features) / sizeof(unsigned);
}
int main() { return legacy::sys::host().n + kit::show(legacy::Info{3}); }
"#,
        ),
        (
            "a.h",
            r#"#pragma once
#include "dep/d.h"
namespace legacy {
struct Info {
  int v;
};
namespace X86 {
enum Feature { F_A, F_B, F_MAX = 40 };
}
namespace sys {
Ref host();
namespace detail { namespace x86 { enum class Vendor { U, I }; Vendor vendor(int *); } }
}
}
"#,
        ),
        ("dep/d.h", dependency.as_str()),
        ("dep/kit.h", &kit),
    ];
    for standard in STANDARDS {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            let tag = format!("open-account-compared-{mode}-{standard}");
            let (patch, _, summary, values) = migrated(&gcc, &tag, standard, options, &files);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            assert!(patch.contains("+int main() { return acme::sys::host().n"), "{tag}: {patch}");
            assert_eq!(values, [row.clone(), row.clone()], "{tag}");
        }
        let [engine, ladders] = [ENGINE, LADDERS].map(|o| [o, &["--records-only"]].concat());
        let tag = format!("open-account-engine-{standard}");
        let (patch, _, summary, values) = migrated(&gcc, &tag, standard, &engine, &files);
        let reasons = rejected(&tag, &summary, &patch);
        assert!(reasons.iter().all(|row| *row == ("finding", "")), "{tag}: {reasons:?}");
        let control = wp463_ladders::report(&summary).get("judged_control").unwrap();
        let first = &wp463_ladders::rows(control, "stays")[0];
        let readers = wp463_ladders::rows(first.get("unpublished").unwrap(), "readers");
        let open = wp463_ladders::rows(&readers[0], "rows").iter().any(|row| {
            let evidence = get_field(row, "evidence").unwrap();
            get_str(evidence, "kind") == Some("DerivedIndeterminate")
                && get_str(evidence, "file").is_some_and(|file| file.ends_with("dep/kit.h"))
        });
        assert!(open, "{tag}: {readers:?}");
        assert_eq!(values[0], row, "{tag}");
        let tag = format!("open-account-ladders-{standard}");
        let (patch, _, summary, values) = migrated(&gcc, &tag, standard, &ladders, &files);
        let stop = get_str(&summary, "stop_reason");
        assert_eq!((stop, patch.as_str()), (Some("base_verified"), ""), "{tag}");
        assert_eq!(values[0], row, "{tag}");
    }
}
