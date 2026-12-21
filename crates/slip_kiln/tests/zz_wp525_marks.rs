//! Review probes for the discard-marks option (Kiln `FrontEndOptions::discard_marks`).
//! Not permanent tests: each states what it attacks.

mod common;
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use std::path::{Path, PathBuf};

use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

struct Fixture {
    root: PathBuf,
    _scratch: case_scratch::Scratch,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let base = case_scratch::Scratch::from_root(common::work_root, &format!("slip-kiln-zz-{name}"))
            .unwrap()
            .canonicalized()
            .unwrap();
        std::fs::create_dir_all(base.join("work")).unwrap();
        Fixture { root: base.join("work"), _scratch: base }
    }
    fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.root.join(rel), text).unwrap();
    }
    fn observer(&self, argv: &[&str]) -> Observer {
        observer(&self.root, argv)
    }
}

fn observer(dir: &Path, argv: &[&str]) -> Observer {
    Observer {
        id: Digest([7; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    }
}

const SRC: &str = r#"
struct Str { Str(const char *); };
struct Meta {};
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class F> using result_t = decltype(static_cast<F &>(*(F *)0)());
template <class From, class To> struct is_convertible {
  static constexpr bool value = __is_convertible_to(From, To);
};
template <class F> class fn_ref;
template <class R> class fn_ref<R()> {
public:
  template <class C, class = enable_if_t<is_convertible<result_t<C>, R>::value>>
  fn_ref(C &&) {}
};
template <class T> concept ConvertibleToStr = is_convertible<T, Str>::value;
inline void dispatch(const char *, fn_ref<Str()>) {}
inline void dispatch(const char *, fn_ref<Meta()>) {}
template <class T> requires ConvertibleToStr<T> int pick(T) { return 0; }
inline int pick(...) { return 1; }
void use_trials() { dispatch("a", [] { return Str("x"); }); }
int picked_meta = pick(Meta{});
int picked_str = pick(Str("y"));

struct S { struct X { int m; }; };
template <class T> inline int inst_body(T) {
  auto l = [] { return requires(typename T::X p) { p.m; }; };
  typename T::X o{};
  return l() + o.m;
}
inline int r_inst = inst_body(S{});

namespace rep_ns { struct Tag {}; }
template <class T>
auto rep_probe(T t) -> decltype(first_fn(t), second_fn(t), 0) { return 1; }
inline int rep_probe(...) { return 0; }
inline int r_rep_a = rep_probe(rep_ns::Tag{});
namespace rep_ns { int first_fn(Tag); }
inline int r_rep_b = rep_probe(rep_ns::Tag{});

struct DnkTag {};
template <class T, class L = decltype([]{})>
auto dnk_miss_fn(int) -> typename T::missing;
template <class T> long dnk_miss_fn(...);
inline int r_dnk = sizeof(dnk_miss_fn<DnkTag>(0));
"#;

type Seen = (usize, String, String, Vec<bool>, usize);

fn run(fx: &Fixture, extra: &[&str], written: bool, written_refs: bool, marks: bool) -> Seen {
    let mut argv = vec!["c++", "-std=c++20"];
    argv.extend_from_slice(extra);
    argv.push("u.cpp");
    let obs = fx.observer(&argv);
    let mut opts = ParseOptions::default();
    opts.written = written;
    opts.written_refs = written_refs;
    opts.discard_marks = marks;
    let (shard, seen) = parse_observer_with(&obs, Phase::Map, 1, opts, |unit| {
        let refs = &unit.ast().written_refs;
        let keys: Vec<String> = refs
            .subst_keys()
            .map(|(id, k)| {
                format!(
                    "{:?} rows={:?} root={:?} places={:?}",
                    k,
                    refs.subst_rows(id),
                    refs.subst_root(id),
                    refs.subst_attempt_places(id)
                )
            })
            .collect();
        let misses = format!("{:?}", refs.spec_misses());
        let dnk = refs
            .spec_misses()
            .iter()
            .filter(|m| format!("{:?}", m.frame) == "DiscardedNoKey")
            .count();
        (refs.subst_discard_marked_len(), keys.join("\n"), misses, refs.subst_certified(unit.ast()), dnk)
    })
    .expect("parse_observer_with");
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    seen.expect("unit")
}

/// Attack: by-outcome verify reads `SpecMissFrame::DiscardedNoKey`; the PR's own test
/// never shows its fixture has one. Non-vacuous here, and every key, row, root, place,
/// miss and certification is compared in full (Debug), for both table modes.
#[test]
fn zz_wp525_discarded_no_key_and_keys_identical_marks_on_off() {
    let fx = Fixture::new("dnk");
    fx.write("u.cpp", SRC);
    for (written, written_refs) in [(true, false), (false, true)] {
        let on = run(&fx, &[], written, written_refs, true);
        let off = run(&fx, &[], written, written_refs, false);
        assert!(on.0 > 0, "marks on records marks");
        assert_eq!(off.0, 0, "marks off records none");
        assert!(on.4 > 0, "fixture has a DiscardedNoKey miss: {}", on.2);
        assert_eq!(on.1, off.1, "keys/rows/roots/places");
        assert_eq!(on.2, off.2, "spec_misses");
        assert_eq!(on.3, off.3, "certification");
        eprintln!("written={written} marks_on={} keys_len={} dnk={}", on.0, on.1.len(), on.4);
    }
}

/// Attack: the migrated line's hidden trial-log switch writes a file; an explicit
/// Some(false) must replace it, so a Slip parse writes nothing.
#[test]
fn zz_wp525_trials_log_on_line_writes_nothing() {
    let fx = Fixture::new("trials");
    fx.write("u.cpp", SRC);
    let log = fx.root.join("trials.log");
    let obs = fx.observer(&["c++", "-std=c++20", "-fkiln-discard-trials-log=trials.log", "u.cpp"]);
    let mut opts = ParseOptions::default();
    opts.written = true;
    let (shard, seen) =
        parse_observer_with(&obs, Phase::Map, 1, opts, |unit| unit.ast().written_refs.subst_discard_marked_len())
            .expect("parse_observer_with");
    eprintln!("status={:?} msg={} marks={seen:?}", shard.outcome.status, shard.outcome.message);
    // Kiln opens the relative log path against the process's directory, not the
    // observer's: check both.
    let cwd_log = std::env::current_dir().unwrap().join("trials.log");
    assert!(!log.exists(), "a Slip parse wrote the line's trial log");
    assert!(!cwd_log.exists(), "a Slip parse wrote the line's trial log in the process directory");
}

/// Check: does the PR's own fixture (wp525_discard_marks_overrides_command_line_and_keeps_keys_identical)
/// hold a DiscardedNoKey miss, as its doc comment implies?
#[test]
fn zz_wp525_pr_fixture_dnk_count() {
    let fx = Fixture::new("prfx");
    let pr_src = SRC.split("\nstruct S {").next().unwrap();
    fx.write("u.cpp", pr_src);
    let on = run(&fx, &[], true, false, true);
    eprintln!("PR fixture: marks_on={} misses={} dnk={}", on.0, on.2, on.4);
}
