//! Review probe (WP-401 round 1): WP-386's K2 (`YAMLTraits.cpp` in small).
//!
//! `docs/wp/WP-386.md` K2: the plan moves `n::M` into a new namespace `b`.
//! In the pre-image, `optional<M> == optional<M>` also finds by ADL
//! `n::operator==(n::MA, std::nullopt_t)`, whose conversion check reads
//! `std::optional<int>`'s `in_place_t` constructor templates
//! (`enable_if_t<is_constructible_v<...>, bool>`). At Kiln `90da59ff0` the
//! image is verified by outcome (55 waived keys). At Kiln `54bcc2504` the
//! key `bindings in alias std::__optional_eq_t<n::M, n::M>` is charged on the
//! pre-image only, and rule R4 refuses the tier: 27 findings, mismatch.
//! The package is the acceptance of Kiln WP-5033 and WP-5055, which named
//! this unit as coming back; this probe fails until it does.

use std::path::Path;
use std::process::Command;

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

const PRE: &str = r"#include <optional>
namespace n {
struct MA : std::optional<int> {};
bool operator==(MA, std::nullopt_t);
inline MA copy(const MA &x) { return x; }
struct M {
  int v;
  friend bool operator==(const M &l, const M &r) { return l.v == r.v; }
};
} // namespace n
bool eq(const std::optional<n::M> &x, const std::optional<n::M> &y) { return x == y; }
";

const POST: &str = r"#include <optional>
namespace n {
struct MA : std::optional<int> {};
bool operator==(MA, std::nullopt_t);
inline MA copy(const MA &x) { return x; }
} // namespace n
namespace b {
struct M {
  int v;
  friend bool operator==(const M &l, const M &r) { return l.v == r.v; }
};
} // namespace b
bool eq(const std::optional<b::M> &x, const std::optional<b::M> &y) { return x == y; }
";

const RULE: &str = "relocate n => :: b
kept n::MA
kept n::operator==(n::MA, std::nullopt_t)
kept n::copy(const n::MA &)
";

fn slip(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(SLIP).args(args).current_dir(dir).output().expect("slip runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn zz_k2_optional_eq_stays_in_the_outcome_tier() {
    let root = std::env::var_os("SLIP_TEST_ROOT")
        .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
        .join(format!("zz-k2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (pre, post) = (root.join("pre"), root.join("post"));
    std::fs::create_dir_all(&pre).unwrap();
    std::fs::create_dir_all(&post).unwrap();
    std::fs::write(pre.join("a.cpp"), PRE).unwrap();
    std::fs::write(post.join("a.cpp"), POST).unwrap();
    std::fs::write(root.join("rule.txt"), RULE).unwrap();
    // The corpus names its compiler `clang++-19`; under `clang++` the image
    // stays in the tier at both pins (WP-386 K2).
    std::fs::write(
        root.join("cdb.json"),
        format!(
            "[{{\"directory\": \"{}\", \"file\": \"a.cpp\", \"command\": \"clang++-19 -std=c++17 -I. -c a.cpp\"}}]\n",
            pre.display()
        ),
    )
    .unwrap();
    let (code, stdout, stderr) =
        slip(&root, &["parse", "--db", "cdb.json", "--store", "store", "-j", "1"]);
    assert_eq!(code, Some(0), "parse: {stderr}");
    let plan = stdout.lines().find_map(|l| l.strip_prefix("plan ")).expect("plan").to_owned();
    let (pre_s, post_s) = (pre.to_str().unwrap(), post.to_str().unwrap());
    let (code, _, stderr) = slip(
        &root,
        &[
            "declare", "--plan", &plan, "--store", "store", "--from", "rule.txt", "--out",
            "d.decl", "--owned", pre_s, "--root", pre_s, "--post", post_s,
        ],
    );
    assert_eq!(code, Some(0), "declare: {stderr}");
    let (code, _, stderr) = slip(
        &root,
        &[
            "verify", "--plan", &plan, "--store", "store", "--round", "1", "--declared",
            "d.decl", "--root", pre_s, "--post", post_s, "--findings", "100000", "--report",
            "rep.json",
        ],
    );
    assert!(matches!(code, Some(0 | 1)), "verify: {stderr}");
    let report = std::fs::read_to_string(root.join("rep.json")).expect("report");
    // WP-386 K2's finding: a key on the pre-image only.
    assert!(!report.contains("\"post\": null"), "a key on one side only (R4)");
    assert!(
        report.contains("\"verified_by_outcome\": 1"),
        "the observer is not in the outcome tier: {stderr}"
    );
}
