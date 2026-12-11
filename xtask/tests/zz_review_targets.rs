//! Review probes for the breadth target registry (`bench/targets.toml`,
//! `spec/harness.md` §6.6.1): lint holes. Each test states what the lint
//! should do; a failing test is a hole.

use xtask::corpus::targets::{check, parse, render_list};

const ROW: &str = "corpus = \"tiny\"\nfrom = \"legacy\"\nto = \"acme\"\n";

fn problems(text: &str) -> Vec<String> {
    let read = |rel: &str| match rel {
        "bench/corpora.toml" => Some("[tiny]\nkiln = \"tiny\"\n".to_owned()),
        "bench/p/stay.policy" => Some("stay legacy::sys::*\n".to_owned()),
        _ => None,
    };
    check(text, &read).into_iter().map(|p| format!("{}: {}", p.line, p.message)).collect()
}

/// §6.6.1: "every target has its `tier` and `state` from the allowed
/// values". An empty string is neither.
#[test]
fn zz_an_empty_tier_or_state_is_refused() {
    for (tier, state) in [("", "planned"), ("manual", "")] {
        let text = format!("[t]\n{ROW}tier = \"{tier}\"\nstate = \"{state}\"\n");
        let got = problems(&text);
        assert!(!got.is_empty(), "tier {tier:?} state {state:?} passes the lint: {:?}", parse(&text));
    }
}

/// A target whose migration is the empty namespace cannot run; the lint
/// should say so rather than `slip migrate run` at the end of a configure.
#[test]
fn zz_an_empty_from_or_to_is_refused() {
    for (from, to) in [("", "acme"), ("legacy", "")] {
        let text = format!(
            "[t]\ncorpus = \"tiny\"\nfrom = \"{from}\"\nto = \"{to}\"\ntier = \"manual\"\nstate = \"planned\"\n"
        );
        assert!(!problems(&text).is_empty(), "from {from:?} to {to:?} passes the lint");
    }
}

/// A line that is neither a header nor `key = value` is dropped by the line
/// reader. Written for `policy`, the target then runs with no policy and
/// the lint says nothing: the target silently is its base's migration.
#[test]
fn zz_a_line_that_is_not_a_key_is_refused() {
    for line in ["policy \"bench/p/stay.policy\"", "policy: \"bench/p/stay.policy\""] {
        let text = format!(
            "[base]\n{ROW}tier = \"manual\"\nstate = \"planned\"\n\
             [base.stay]\nbase = \"base\"\ntier = \"manual\"\nstate = \"planned\"\n{line}\n"
        );
        let got = problems(&text);
        let policy = parse(&text).ok().and_then(|t| {
            t.into_iter().find(|t| t.name == "base.stay").map(|t| t.policy)
        });
        assert!(
            !got.is_empty(),
            "{line:?} passes the lint; the target's policy is {policy:?}:\n{}",
            parse(&text).map(|t| render_list(&t)).unwrap_or_default()
        );
    }
}

/// Inheritance of a policy is the design's (every key but `base`, `tier`,
/// `state`), and `target list` shows it on the child: not silent.
#[test]
fn zz_an_inherited_policy_is_shown_by_list() {
    let text = format!(
        "[base]\n{ROW}tier = \"manual\"\nstate = \"planned\"\npolicy = \"bench/p/stay.policy\"\n\
         [base.child]\nbase = \"base\"\ntier = \"manual\"\nstate = \"planned\"\n"
    );
    assert_eq!(problems(&text), Vec::<String>::new());
    let list = render_list(&parse(&text).unwrap());
    let child = list.lines().find(|l| l.starts_with("base.child ")).unwrap();
    assert!(child.contains("policy bench/p/stay.policy"), "{list}");
}
