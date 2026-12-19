//! Review probe (WP-284 round 2): the right twin of each rename-form
//! wrong image in `tests/rename/wp284_wrong_images.rs`. The same tree,
//! renamed to `helper2` (nothing captures it), is accepted by outcome and
//! written, so the refusal of `--to probe` there is the capture's.

#![cfg(target_os = "linux")]

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::path::Path;
use std::process::Stdio;

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn slip(root: &Path, args: &[&str]) -> Run {
    let mut cmd = proc::program(SLIP);
    cmd.args(args).current_dir(root).stdin(Stdio::null());
    let out = cmd.output().expect("run slip");
    Run {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// Renames `legacy::helper` to `to` in a one-unit tree of `text`; returns
/// the run, the unit before and the unit after.
fn rename_in(name: &str, text: &str, to: &str) -> (Run, String, String) {
    let scratch =
        case_scratch::Scratch::from_root(common::work_root, &format!("zz284-{name}")).unwrap();
    let root = scratch.canonicalized().unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.cpp"), text).unwrap();
    let dir = root.to_str().unwrap();
    std::fs::write(
        root.join("cdb.json"),
        format!(
            "[{{\"directory\": \"{dir}\", \"file\": \"src/a.cpp\", \"command\": \"clang++ \
             -std=c++17 -c src/a.cpp\"}}]\n"
        ),
    )
    .unwrap();
    let plan = slip(&root, &["plan", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(plan.code, Some(0), "{}{}", plan.stdout, plan.stderr);
    let plan_id = plan
        .stdout
        .lines()
        .find_map(|l| l.strip_prefix("plan "))
        .unwrap()
        .split(':')
        .next()
        .unwrap()
        .trim()
        .to_owned();
    let run = slip(
        &root,
        &[
            "rename",
            "--plan",
            &plan_id,
            "--from",
            "legacy::helper",
            "--to",
            to,
            "--owned",
            "src",
            "--store",
            "store",
            "-j",
            "1",
            "--write",
        ],
    );
    let after = std::fs::read_to_string(root.join("src/a.cpp")).unwrap();
    (run, text.to_owned(), after)
}

fn show(r: &Run) -> String {
    format!("exit {:?}\n{}\n{}", r.code, r.stdout, r.stderr)
}


#[allow(dead_code)]
const CALLEE_FLIP: &str = "namespace kit {
template <class T> constexpr bool empty_v() { return __is_empty(T); }
template <class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template <unsigned I, class H, bool = is_empty<H>::value> struct Head_base { H head; };
template <class A, class B> struct tuple : Head_base<0, A>, Head_base<1, B> {
  tuple(A a, B b) : Head_base<0, A>{a}, Head_base<1, B>{b} {}
  A &first() { return static_cast<Head_base<0, A> &>(*this).head; }
  B &second() { return static_cast<Head_base<1, B> &>(*this).head; }
};
}
namespace legacy {
struct X { int v; };
template <class U> void helper(U) {}
template <class T> auto f(T t, int) -> decltype(probe(t), 1) { return 1; }
template <class T> int f(T, long) { return 2; }
int g(X x) { kit::tuple<X, long> t{x, 4}; return f(x, 0) + t.second() - 2 + t.first().v; }
}
int main() { return legacy::g(legacy::X{3}); }
";
const CANDIDATE_ADDED: &str = "namespace kit {
template <class T> constexpr bool empty_v() { return __is_empty(T); }
template <class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template <unsigned I, class H, bool = is_empty<H>::value> struct Head_base { H head; };
template <class A, class B> struct tuple : Head_base<0, A>, Head_base<1, B> {
  tuple(A a, B b) : Head_base<0, A>{a}, Head_base<1, B>{b} {}
  A &first() { return static_cast<Head_base<0, A> &>(*this).head; }
  B &second() { return static_cast<Head_base<1, B> &>(*this).head; }
};
}
namespace legacy {
struct X { int v; };
template <class U> void helper(U) {}
template <class T> auto f(T t, int) -> decltype(probe(t), 1) { return 1; }
template <class T> int f(T, long) { return 2; }
int g(X x) { kit::tuple<X, long> t{x, 4}; return f(x, 0L) + t.second() - 2 + t.first().v; }
}
int main() { return legacy::g(legacy::X{3}); }
";
const PARTIAL_FLIP: &str = "namespace kit {
template <class T, T v> struct constant { static constexpr T value = v; };
template <class T> constexpr bool empty_v() { return __is_empty(T); }
template <class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template <unsigned I, class H, bool = is_empty<H>::value> struct Head_base { H head; };
template <class...> using void_t = void;
template <class A, class B> struct tuple : Head_base<0, A>, Head_base<1, B> {
  tuple(A a, B b) : Head_base<0, A>{a}, Head_base<1, B>{b} {}
  A &first() { return static_cast<Head_base<0, A> &>(*this).head; }
  B &second() { return static_cast<Head_base<1, B> &>(*this).head; }
};
}
namespace legacy {
struct S { int v; };
template <class U> int helper(U *) { return 7; }
template <class T, class = void> struct has_probe : kit::constant<bool, false> {};
template <class T> struct has_probe<T, kit::void_t<decltype(probe((T *)0))>> : kit::constant<bool, true> {};
template <class T> int call() {
  kit::tuple<T, long> t{T{3}, 4};
  if constexpr (has_probe<T>::value) return 100; else return t.second() - 2 + t.first().v;
}
}
int main() { return legacy::call<legacy::S>(); }
";

/// The right twin of each wrong image: the SAME tree renamed to a name
/// nothing captures is accepted by outcome and written, so the refusal of
/// `--to probe` comes from the capture, not from the tree.
fn assert_twin(name: &str, text: &str, written: &str) {
    let (run, _, after) = rename_in(name, text, "helper2");
    eprintln!("{name}:\n{}", show(&run));
    assert!(run.stdout.lines().any(|l| l == "state verified_by_outcome"), "{}", show(&run));
    assert!(run.stdout.lines().any(|l| l.starts_with("tier by_outcome")), "{}", show(&run));
    assert_eq!(run.code, Some(0), "{}", show(&run));
    assert!(after.contains(written), "{after}");
}

#[test]
fn zz_wp284r2_candidate_added_twin_is_accepted_by_outcome() {
    assert_twin("r2-candidate-added-twin", CANDIDATE_ADDED, "void helper2(U)");
}

#[test]
fn zz_wp284r2_partial_flip_twin_is_accepted_by_outcome() {
    assert_twin("r2-partial-flip-twin", PARTIAL_FLIP, "int helper2(U *)");
}

/// `status_of` (check.rs): residue that is only a `mention` is not a
/// reason of row 5 (`spec/edits.md` §7.4 row 5), so a rename accepted by
/// outcome whose residue is a mention alone exits 0.
#[test]
fn zz_wp284r2_by_outcome_with_mention_residue_exits_0() {
    let text = format!("{CALLEE_FLIP}// legacy::helper is kept for old callers\n");
    let (run, _, after) = rename_in("r2-mention", &text, "helper2");
    eprintln!("mention:\n{}", show(&run));
    assert!(run.stdout.lines().any(|l| l == "state verified_by_outcome"), "{}", show(&run));
    assert!(
        run.stdout.lines().any(|l| l.starts_with("residue:") && !l.ends_with("mentions 0")),
        "{}",
        show(&run)
    );
    assert_eq!(run.code, Some(0), "{}", show(&run));
    assert!(after.contains("void helper2(U)"), "{after}");
}
