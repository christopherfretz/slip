//! A row that differs and has no known place, in a reader that the outcome digest judges
//! (`spec/landed/migrate/WP-1104.md`). The digest has the result of the row where live code
//! uses it, so it accepts the right program and refuses the wrong one. The compiled
//! comparison needs the place and accepts neither.

use super::super::tried_candidates::by_hand;
use super::*;

const ONLY: [&str; 2] = ["--outcome-digest", "only"];
const FIRST: [&str; 2] = ["--outcome-digest", "first"];
/// The reasons for which the front end names no place.
const REPLAY: &str = "place/incomplete (UnsweptSpecReplay)";
const VARIABLE: &str = "place/variable";

/// A program whose move makes a lookup in a template find one more function of `acme`.
struct Form {
    tag: &'static str,
    files: Vec<(&'static str, String)>,
    /// What the program returns, and what the wrong one returns once it has moved.
    values: [i32; 2],
    standards: [&'static str; 2],
    /// A row without a place: its kind, its name, and why it has none. `None` if every row
    /// that differs has a place.
    row: Option<[&'static str; 3]>,
}

/// What a run ended with.
struct Ended {
    code: i32,
    out: String,
    ran: Ran,
    conflicts: Option<Value>,
}

impl Form {
    /// The files with the functions `names` in `acme`.
    fn with(&self, names: &str) -> Vec<(&'static str, String)> {
        self.files.iter().map(|(path, text)| (*path, text.replace("NAMES", names))).collect()
    }

    fn run(&self, names: &str, compiler: &Compiler, standard: &str, options: &[&str]) -> Ended {
        let files = self.with(names);
        let files: Vec<_> = files.iter().map(|(path, text)| (*path, &**text)).collect();
        let tag = format!("u{}{}", self.tag, names.len());
        let options = [&[ENGINE, "--rounds-dir", "ROOT/rounds"], options].concat();
        let case = Case::new(&tag, &files);
        let (code, _, ran) = case.run_beside(compiler, standard, &options, "\"-c\"", &[]);
        let out = fs::read_to_string(ran.root.join("stdout")).unwrap();
        let conflicts = fs::read(ran.root.join("rounds/conflicts.json")).ok();
        let conflicts = conflicts.map(|list| json::parse(&list).unwrap());
        Ended { code, out, ran, conflicts }
    }

    fn by_hand(&self, names: &str, compiler: &Compiler, standard: &str) -> [i32; 2] {
        let files = self.with(names);
        let files: Vec<_> = files.iter().map(|(path, text)| (*path, &**text)).collect();
        by_hand(&files, compiler, standard)
    }

    /// The image is published, the program returns what it did, and the row is listed as
    /// released, with its reader and why it has no place.
    fn published(&self, ended: &Ended, compiler: &Compiler, standard: &str) {
        let Ended { code, out, ran, conflicts } = ended;
        assert_eq!(*code, 0, "{}: {out}\n{conflicts:?}", ran.at);
        moved(ran, compiler, standard, [self.values[0]; 2]);
        assert!(ran.patch.contains("+namespace acme"), "{}: {}", ran.at, ran.patch);
        assert!(ran.patch.contains("-namespace legacy"), "{}: {}", ran.at, ran.patch);
        let listed = get_field(&ran.summary, "released_by_digest").unwrap();
        let Some([kind, name, why]) = self.row else {
            assert_eq!(get_u64(listed, "readers"), Some(0), "{}: {listed:?}", ran.at);
            assert!(!out.contains("released, place_not_known"), "{}: {out}", ran.at);
            return;
        };
        assert_eq!(get_u64(listed, "readers"), Some(1), "{}: {listed:?}", ran.at);
        let of = |row: &&Value| get_str(row, "name") == Some(name);
        let row = rows(listed, "rows").iter().find(of);
        let row = row.unwrap_or_else(|| panic!("{}: {listed:?}", ran.at));
        let said = ["row", "class", "why"].map(|field| get_str(row, field).unwrap());
        assert_eq!(said, [kind, "place_not_known", why], "{}", ran.at);
        let [Value::Str(reader)] = rows(row, "readers") else { panic!("{}: {row:?}", ran.at) };
        assert!(reader.ends_with("/m.cpp"), "{}: {reader}", ran.at);
        let line = format!("released, place_not_known: {why}: {kind} `{name}`, in 1 reader(s)");
        assert!(out.lines().any(|of| of.starts_with(&line)), "{}: {out}", ran.at);
    }

    /// Nothing is published, and the digest is what refuses the reader.
    fn refused_by_the_digest(&self, ended: &Ended) {
        let Ended { code, out, ran, conflicts } = ended;
        assert_eq!((*code, &*ran.patch), (1, ""), "{}: {out}", ran.at);
        let items = rows(conflicts.as_ref().unwrap(), "items");
        let kinds: Vec<_> = items.iter().map(|item| get_str(item, "kind").unwrap()).collect();
        assert_eq!(kinds, ["digest_different"], "{}: {items:?}", ran.at);
        let listed = get_field(&ran.summary, "released_by_digest").unwrap();
        assert_eq!(get_u64(listed, "readers"), Some(0), "{}: {listed:?}", ran.at);
    }

    /// `right` is published and `wrong` refused, by the digest.
    fn judged(&self, right: &str, wrong: &str) {
        for compiler in compilers() {
            for standard in self.standards {
                let [before, after] = self.values;
                assert_eq!(self.by_hand(right, &compiler, standard), [before; 2]);
                assert_eq!(self.by_hand(wrong, &compiler, standard), [before, after]);
                let ended = self.run(right, &compiler, standard, &ONLY);
                self.published(&ended, &compiler, standard);
                let ended = self.run(wrong, &compiler, standard, &ONLY);
                self.refused_by_the_digest(&ended);
            }
        }
    }
}

/// `asks` of `wp937_an_edges_only_binding_row_at_any_place_is_decided_by_the_code`: a
/// concept in the condition of a function template.
fn asks() -> Form {
    let own = "#pragma once
#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; }
template <class T> concept puts = requires(T t) { put(other::Os(), t); };
template <class T> int ask() { if constexpr (puts<T>) return 11; else return 5; }
";
    let main = "#include \"own.h\"
int use() { return ask<legacy::K>(); }
void named(legacy::K) { }
int main() { return use() + legacy::K().k; }
";
    let files = [("dep/w.h", OTHERS), ("dep/t.h", &acme("NAMES")), ("own.h", own), ("m.cpp", main)]
        .map(|(path, text)| (path, text.to_owned()));
    Form {
        tag: "asks",
        files: files.into(),
        values: [11, 5],
        standards: ["c++20", "c++23"],
        row: Some(["derived_changed", "bindings in the satisfaction of puts<acme::K>", REPLAY]),
    }
}

/// A detection idiom of a read-only library asks whether `rbegin` of a moved class is a
/// call.
fn detection() -> Form {
    let dep = "#pragma once
#include <type_traits>
#include <utility>
namespace acme {
NAMES}
namespace dep {
template <class T> using has_rb = decltype(rbegin(std::declval<T &>()));
template <class, class = void> struct det : std::false_type { };
template <class T> struct det<T, std::void_t<has_rb<T>>> : std::true_type { };
template <class T> int pick(T &) { if constexpr (det<T>::value) return 1; else return 2; }
}
";
    let main = "#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; }
int main() { legacy::K k; return dep::pick(k) + k.k; }
";
    Form {
        tag: "detection",
        files: vec![("dep/t.h", dep.to_owned()), ("m.cpp", main.to_owned())],
        values: [2, 1],
        standards: ["c++17", "c++23"],
        row: None,
    }
}

/// The same through a variable template, as `std::is_detected_v` is written. The question
/// is first asked in the variable.
fn detection_in_a_variable() -> Form {
    let mut form = detection();
    form.tag = "detection-v";
    let text = &mut form.files[0].1;
    let value = "template <class T> inline constexpr bool det_v = det<T>::value;\ntemplate <class T> int pick";
    *text =
        text.replace("template <class T> int pick", value).replace("(det<T>::value)", "(det_v<T>)");
    form.row = Some(["derived_indeterminate", "bindings in alias dep::has_rb<acme::K>", VARIABLE]);
    form
}

/// The initializer of a static member of a read-only class template calls a function of
/// the argument's namespace.
fn member() -> Form {
    let dep = "#pragma once
namespace acme {
NAMES}
namespace dep {
char probe(...);
template <class T> struct Impl { static constexpr int Mask = sizeof(probe(T())); };
}
";
    let main = "#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; }
int main() { return dep::Impl<legacy::K>::Mask + legacy::K().k; }
";
    Form {
        tag: "member",
        files: vec![("dep/t.h", dep.to_owned()), ("m.cpp", main.to_owned())],
        values: [1, 4],
        standards: ["c++17", "c++23"],
        row: Some(["derived_changed", "dep::Impl<acme::K>::Mask::<definition>", VARIABLE]),
    }
}

/// One more `rbegin` that takes no `K`, and one that takes everything.
const NO_RBEGIN: &str = "template <class T> struct ranged { static constexpr bool value = false; };
template <class T, class = std::enable_if_t<ranged<T>::value>> int *rbegin(T &);
";
const ANY_RBEGIN: &str = "template <class T> int *rbegin(T &);\n";
/// One more `probe` that is selected and has the size of the other, and one of another size.
const SAME_PROBE: &str = "template <class T> char probe(T);\n";
const OTHER_PROBE: &str = "template <class T> int probe(T);\n";

#[test]
fn wp1104_a_concept_without_a_place_is_judged_by_the_digest() {
    asks().judged(DROPPED, AMBIGUOUS);
}

#[test]
fn wp1104_a_detection_idiom_without_a_place_is_judged_by_the_digest() {
    detection_in_a_variable().judged(NO_RBEGIN, ANY_RBEGIN);
}

/// Each row that differs has a place, so the list is empty.
#[test]
fn wp1104_a_detection_idiom_in_a_function_is_judged_by_the_digest() {
    detection().judged(NO_RBEGIN, ANY_RBEGIN);
}

#[test]
fn wp1104_a_static_member_without_a_place_is_judged_by_the_digest() {
    member().judged(SAME_PROBE, OTHER_PROBE);
}

fn forms() -> [(Form, &'static str); 3] {
    [(asks(), DROPPED), (detection_in_a_variable(), NO_RBEGIN), (member(), SAME_PROBE)]
}

/// `first` asks no compiler about a reader that an equal digest accepts. The command names
/// one that is not on the machine.
#[test]
fn wp1104_first_accepts_such_a_row_without_a_compiler() {
    for (form, right) in forms() {
        let standard = form.standards[0];
        let absent = Compiler { path: "/nowhere/bin/clang++-19".into(), ..clang() };
        let allowed = "--allow-not-compiled=/nowhere/bin/clang++-19";
        let ended = form.run(right, &absent, standard, &[&FIRST[..], &[allowed]].concat());
        form.published(&ended, &clang(), standard);
    }
}

/// Without a digest the compiled comparison decides, and it needs the place: as before.
#[test]
fn wp1104_the_compiled_comparison_still_needs_a_place() {
    let _back_out = back_out::back_out();
    for (form, right) in forms() {
        let standard = form.standards[0];
        for compiler in compilers() {
            let ended = form.run(right, &compiler, standard, &[]);
            assert_eq!(ended.code, 0, "{}: {}", ended.ran.at, ended.out);
            left_open(&ended.ran, PLACE);
            left_open(&ended.ran, form.row.unwrap()[2]);
            assert!(get_field(&ended.ran.summary, "released_by_digest").is_none());
        }
    }
}

/// The cross-check asks for what the compiled comparison asks, so it does not confirm
/// such a reader (WP-953 §3).
#[test]
fn wp1104_the_cross_check_does_not_confirm_such_a_row() {
    for (form, right) in forms() {
        let options = [&ONLY[..], &["--cross-check-compiled"]].concat();
        let ended = form.run(right, &clang(), form.standards[0], &options);
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
        let [item] = rows(ended.conflicts.as_ref().unwrap(), "items") else {
            panic!("{}: {:?}", ended.ran.at, ended.conflicts)
        };
        assert_eq!(get_str(item, "kind"), Some("cross_check_unanswered"), "{item:?}");
        assert!(get_str(item, "message").unwrap().contains(PLACE), "{item:?}");
    }
}

/// `--hold-unseen-rows` holds the reader against an equal digest too.
#[test]
fn wp1104_the_option_holds_such_a_row_under_the_digest() {
    for (form, right) in forms() {
        let options = [&ONLY[..], &["--hold-unseen-rows"]].concat();
        let ended = form.run(right, &clang(), form.standards[0], &options);
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
        assert!(ended.ran.said.contains(PLACE), "{}: {}", ended.ran.at, ended.ran.said);
        let listed = get_field(&ended.ran.summary, "released_by_digest").unwrap();
        assert_eq!(get_u64(listed, "readers"), Some(0), "{listed:?}");
    }
}

/// A limit of the closed world (`spec/landed/migrate/WP-1104.md` §3): no live code uses
/// the result that changes, so the digest is equal. The image is published, and the row
/// is listed.
#[test]
fn limit_wp1104_a_result_that_no_live_code_uses_is_released() {
    let main = "#include \"own.h\"
inline int never() { return ask<legacy::K>(); }
void named(legacy::K) { }
int main() { return 11 + legacy::K().k; }
";
    let mut form = asks();
    form.tag = "never";
    form.row.as_mut().unwrap()[0] = "derived_indeterminate";
    form.files.last_mut().unwrap().1 = main.to_owned();
    let mut called = Form { files: form.files.clone(), ..asks() };
    let text = &mut called.files.last_mut().unwrap().1;
    *text = text.replace("return 11", "return never()");
    assert_eq!(called.by_hand(AMBIGUOUS, &clang(), "c++20"), [11, 5]);
    let ended = form.run(AMBIGUOUS, &clang(), "c++20", &ONLY);
    form.published(&ended, &clang(), "c++20");
}
