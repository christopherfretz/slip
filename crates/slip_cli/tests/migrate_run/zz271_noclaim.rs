//! Probes (WP-271/WP-276): two commands read one shared header; command B's
//! own split session (or one row query) refuses at a site live in B while
//! command A's admits. Each probe records what B claims at the shared site,
//! whether the edit publishes, and what the publication gate does with B.
//!
//! B's split session is refused by a declaration of the new root's name in B
//! alone (`namespace acme {}`): Kiln's fresh-name check refuses the session
//! with `QualifierUnstable` (`validate_new_root`). A has no such declaration.
//!
//! The third no-claim path (`Decision::Nothing => continue` in the claims
//! walk) has no probe: `propose::decide` gives `Nothing` only for a `Prefix`
//! or `Tail` row, and the walk skips those rows before deciding, so the arm is
//! never taken; nor does the decision read the session.
use super::*;

/// One `slip migrate run` (`legacy` to `acme`, `dep/` read-only) with the
/// refusal-chain census on.
struct Probe {
    _root: case_scratch::Scratch,
    src: PathBuf,
    out: PathBuf,
    summary: Value,
}

impl Probe {
    fn run(tag: &str, files: &[(&str, &str)], tus: &[&str], policy: &str) -> Self {
        let root = test_root(&format!("zz271-{tag}"));
        let src = root.join("src");
        fs::create_dir_all(src.join("dep")).unwrap();
        for (path, text) in files {
            fs::write(src.join(path), text).unwrap();
        }
        write_cdb(&src, oracle::oracle().as_command_word(), tus);
        fs::write(root.join("policy"), policy).unwrap();
        let out = root.join("out");
        fs::create_dir(&out).unwrap();
        let mut cmd = proc::program(slip_bin());
        cmd.args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        for (flag, path) in [
            ("--db", &src.join("compile_commands.json")),
            ("--owned", &src),
            ("--readonly", &src.join("dep")),
            ("--policy", &root.join("policy")),
            ("--store", &out.join("store")),
            ("--summary", &out.join("summary.json")),
            ("--patch", &out.join("final.patch")),
            ("--vfs", &out.join("vfs.json")),
            ("--declared", &out.join("declared.decl")),
            ("--relative-to", &src),
        ] {
            cmd.arg(flag).arg(path);
        }
        cmd.env("SLIP_HARNESS", "1");
        cmd.env("SLIP_REQUAL_CENSUS", "1");
        let done = cmd.output().unwrap();
        assert!(
            done.status.success(),
            "{tag}: {}\n{}",
            String::from_utf8_lossy(&done.stdout),
            String::from_utf8_lossy(&done.stderr)
        );
        let summary = json::parse(&fs::read(out.join("summary.json")).unwrap()).unwrap();
        Self { _root: root, src, out, summary }
    }

    fn store(&self, name: &str) -> String {
        fs::read_to_string(self.out.join("store").join(name)).unwrap_or_default()
    }

    fn patch(&self) -> String {
        fs::read_to_string(self.out.join("final.patch")).unwrap_or_default()
    }

    /// Round `r`'s `requal-chains.<r>` line at `file`+`lo`, split into columns.
    fn chain(&self, r: usize, file: &str, lo: usize) -> Option<Vec<String>> {
        let path = self.src.join(file);
        let (path, lo) = (path.to_string_lossy().into_owned(), lo.to_string());
        self.store(&format!("requal-chains.{r}")).lines().find_map(|l| {
            let cols: Vec<String> = l.split('\t').map(str::to_owned).collect();
            (cols.len() > 3 && cols[1] == path && cols[2] == lo).then_some(cols)
        })
    }

    /// Round `r`'s `pins-explain.<r>` site line (cause, reason, obs) at `file`+`lo`.
    fn site(&self, r: usize, file: &str, lo: usize) -> Option<(String, String, String)> {
        let path = self.src.join(file).to_string_lossy().into_owned();
        self.store(&format!("pins-explain.{r}")).lines().find_map(|l| {
            let cols: Vec<&str> = l.split('\t').collect();
            (cols.len() > 5 && cols[0] == "site" && cols[3] == path && cols[4] == lo.to_string())
                .then(|| {
                    let obs = cols.iter().find(|c| c.starts_with("obs=")).copied().unwrap_or("");
                    (cols[1].to_owned(), cols[2].to_owned(), obs.to_owned())
                })
        })
    }

    fn unit(&self, main: &str) -> &Value {
        let Some(Value::Array(units)) = get_field(&self.summary, "units") else { panic!("units") };
        units
            .iter()
            .find(|u| get_str(u, "main_path").is_some_and(|p| p.ends_with(&format!("/{main}"))))
            .unwrap()
    }
}

fn at(text: &str, needle: &str) -> usize {
    text.find(needle).unwrap_or_else(|| panic!("{needle:?} in {text}"))
}

/// Path 1 (`retained::session`'s `refuse` gives `None` when `using_only`): the
/// plan's only rows are a checked using-declarator (an operator) and directive
/// retargets. B's session is refused, so B has no projection at all, and the
/// using-declarator's spelling asks for one and refuses
/// `declarator_placement_unknown` with no `split_session` link (A replaces it).
/// The site is refused, its holder pinned; nothing publishes. The control (B
/// without `namespace acme {}`) replaces in both and publishes.
#[test]
fn zz271_using_only_session_refusal_still_refuses_the_site() {
    const H: &str = "#pragma once
namespace legacy {
namespace mv { struct V { int x; }; inline int operator+(V a, V b) { return a.x + b.x; } }
namespace st { inline int s() { return 2; } }
}
using namespace legacy::mv;
namespace app { using legacy::mv::operator+; }
";
    const A: &str = "#include \"h.h\"
int main() { V a{1}, b{2}; return app::operator+(a, b) - 3 + legacy::st::s() - 2; }
";
    const B: &str = "#include \"h.h\"\nnamespace acme {}\nint g() { V a{1}; return a.x; }\n";
    const B_PLAIN: &str = "#include \"h.h\"\nint g() { V a{1}; return a.x; }\n";
    let policy = "stay legacy::st::s()\n";
    let site = at(H, "legacy::mv::operator+");

    let control = Probe::run(
        "using-only-control",
        &[("h.h", H), ("a.cpp", A), ("b.cpp", B_PLAIN)],
        &["a.cpp", "b.cpp"],
        policy,
    );
    assert_eq!(get_str(&control.summary, "stop_reason"), Some("refusal_free"));
    assert!(control.patch().contains("using ::acme::mv::operator+;"), "{}", control.patch());

    let probe = Probe::run(
        "using-only",
        &[("h.h", H), ("a.cpp", A), ("b.cpp", B)],
        &["a.cpp", "b.cpp"],
        policy,
    );
    let chain = probe.chain(1, "h.h", site).expect("B's refusal chain");
    assert_eq!(chain[5], "obs=1", "{chain:?}");
    assert_eq!(chain[8], "signature=declarator=refused:declarator_placement_unknown", "{chain:?}");
    assert!(!chain.iter().any(|c| c.contains("split_session")), "{chain:?}");
    assert_eq!(
        probe.site(1, "h.h", site),
        Some(("site_refused".into(), "declarator_placement_unknown".into(), "obs=1".into()))
    );
    // Round 2 plans with the holder pinned; the gate rejects B's image of it
    // (B's own `acme` changes) and freezes B; nothing publishes.
    let b = probe.unit("b.cpp");
    assert_eq!(get_field(b, "frozen"), Some(&Value::Bool(true)), "{b:?}");
    assert!(probe.store("frozen-explain.3").contains("cause=\"verify_rejected\""));
    assert!(probe.patch().is_empty(), "{}", probe.patch());
}

/// Path 2 (`wrapped_fallback` in the claims walk): a wrapped header whose
/// staying declarator `cl::stayer` is respelled through a pair. B's session
/// is refused (`split_session=refused:QualifierUnstable` on B's moving
/// declarator `cl::mover`). On the staying declarator the fallback finds the
/// pair's movers as cures, refuses and unpairs (WP-351), and the walk again
/// keeps the name: B's final claim there is `keep`, A's a `replace`, so the
/// site is `contested`. Nothing publishes.
#[test]
fn zz271_wrapped_session_refusal_unpairs_and_keeps() {
    const H: &str = "#pragma once
#include \"dep/ro.h\"
namespace legacy {
namespace sys { namespace inner {} }
namespace cl {
int stayer();
int mover();
}
}
using namespace legacy;
inline int cl::stayer() { return 2; }
inline int cl::mover() { return 1; }
";
    const RO: &str = "#pragma once
namespace legacy { namespace sys { namespace inner { inline int stays() { return 2; } } } }
";
    const A: &str = "#include \"h.h\"\nint main() { return cl::stayer() + cl::mover() - 3; }\n";
    const B: &str = "#include \"h.h\"\nnamespace acme {}\nint g() { return cl::stayer(); }\n";
    let files = [("dep/ro.h", RO), ("h.h", H), ("a.cpp", A), ("b.cpp", B)];
    let probe = Probe::run("wrapped", &files, &["a.cpp", "b.cpp"], "stay legacy::cl::stayer\n");
    let mover = probe.chain(1, "h.h", at(H, "cl::mover() {")).expect("B's mover chain");
    assert_eq!(mover[5], "obs=1", "{mover:?}");
    assert_eq!(
        mover[8],
        "signature=split_session=refused:QualifierUnstable > declarator=blocked_by:split_session",
        "{mover:?}"
    );
    assert_eq!(
        probe.site(1, "h.h", at(H, "cl::stayer() {")),
        Some(("contested".into(), "none".into(), "obs=1".into()))
    );
    assert!(probe.patch().is_empty(), "{}", probe.patch());
}

/// F5: B's split session is admitted and only the row's spelling refuses (a
/// comment inside the written name). Both commands claim `refuse` at the
/// site (`obs=2`), after `split_session=admitted`: a row refusal is a refuse
/// claim, never no claim.
#[test]
fn zz271_row_refusal_after_admitted_session_is_a_refuse_claim() {
    const H: &str = "#pragma once
namespace legacy {
namespace cl {
int stayer();
int mover(int);
}
}
using namespace legacy;
inline int cl:: /* c */ mover(int) { return 1; }
";
    const A: &str = "#include \"h.h\"
int legacy::cl::stayer() { return 2; }
int main() { return legacy::cl::mover(1) + legacy::cl::stayer() - 3; }
";
    const B: &str = "#include \"h.h\"\nint g() { return legacy::cl::mover(1); }\n";
    let files = [("h.h", H), ("a.cpp", A), ("b.cpp", B)];
    let probe = Probe::run("f5", &files, &["a.cpp", "b.cpp"], "stay legacy::cl::stayer\n");
    let site = at(H, "cl:: /* c */");
    let chain = probe.chain(1, "h.h", site).expect("row chain");
    assert_eq!(chain[5], "obs=2", "{chain:?}");
    assert_eq!(chain[8], "signature=spell=refused:comment_in_name", "{chain:?}");
    assert!(
        chain.iter().any(|c| c.starts_with("step=split_session;outcome=admitted")),
        "{chain:?}"
    );
    assert_eq!(
        probe.site(1, "h.h", site),
        Some(("site_refused".into(), "comment_in_name".into(), "obs=2".into()))
    );
    assert!(probe.patch().is_empty(), "{}", probe.patch());
}
