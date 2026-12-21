//! One physical argument write must work at every delivery, in every reader.
use super::wp438_judge::{run_configured, run_with_options};
use super::wp463_ladders::{report, rows};
use super::wp512_created::verify;
use super::*;

fn at(map: &Value, offset: usize) -> &Value {
    let mut sites = rows(map, "sites").iter().filter(|s| get_u64(s, "lo") == Some(offset as u64));
    let site = sites.next().unwrap();
    assert!(sites.next().is_none(), "one ladder per write");
    site
}

fn confirmed(site: &Value, rung: u64) {
    assert_eq!(rows(site, "classes"), [Value::Str("spell_rejected".into())]);
    assert_eq!(get_u64(site, "candidates"), Some(2));
    assert_eq!(get_u64(site, "rung"), Some(rung));
    assert_eq!(get_str(site, "comparison"), Some("confirmed"));
}

fn vector(check: &str) {
    let header = r"#include <vector>
namespace legacy {
template <class R, class E> bool is_contained(const R &Range, const E &Element) {
  for (auto &X : Range) if (X == Element) return true;
  return false;
}
} // namespace legacy
";
    let source = format!(
        r#"#include "a.h"
#define Check(C) do {{ if (!(C)) return false; }} while (false)
template <class T> bool f(const std::vector<T> &V, T E) {{
  {check}
  return legacy::is_contained(V, E);
}}
bool use() {{ return f(std::vector<int>{{1}}, 1); }}
"#
    );
    let root = test_root("wp527-vector");
    let summary = run_configured(
        &root,
        "4",
        &source,
        "",
        &[("a.h", header)],
        &[
            "--site-ladders",
            "--closed-world",
            "--placement-assumptions",
            "--max-rounds",
            "6",
            "--declared",
            root.join("declared").to_str().unwrap(),
        ],
        |db| {
            // Match the C++17 vector probe, including the standard library it instantiates.
            let commands = fs::read_to_string(db).unwrap();
            fs::write(db, commands.replace("-std=c++20", "-std=c++17")).unwrap();
        },
    );
    let map = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(rows(summary.get("sides").unwrap(), "movers").len(), 1);
    assert_eq!(get_u64(map, "unoffered"), Some(0));
    assert_eq!(rows(map, "blame").len(), 1);
    for (offset, _) in source.match_indices("legacy::is_contained") {
        confirmed(at(map, offset), 1);
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains(&format!("+  {}", check.replace("legacy", "acme"))), "{patch}");
    assert!(patch.contains("+  return acme::is_contained(V, E);"), "{patch}");
    verify(&root, &summary, 0);
}

#[test]
fn wp527_vector_check_and_file_call_move_together() {
    vector("Check(legacy::is_contained(V, E));");
}

#[test]
fn wp527_hand_expanded_vector_check_keeps_both_calls() {
    vector("if (!(legacy::is_contained(V, E))) return false;");
}

const PICK: &str = "namespace legacy { template<class T> int pick(T x) { return x; } }\n";
const CHECK: &str = "#define CHECK(c) (c)\n";
const CALL: &str = "template<class T> int call(T x) { return CHECK(legacy::pick(x)); }\n";
const USE: &str = "int use() { return call(1); }\n";

struct Trial {
    summary: Value,
    first: Value,
    patch: String,
}

fn trial(source: &str, extra: &[(&str, &str)]) -> Trial {
    let root = test_root("wp527");
    let dir = root.join("rounds");
    let summary = run_with_options(
        &root,
        "6",
        source,
        "",
        extra,
        &["--site-ladders", "--no-old-spelling-aliases", "--rounds-dir", dir.to_str().unwrap()],
    );
    // A pin can hide the original refusal on the final map.
    let pass = &rows(report(&summary), "blame")[0];
    let round = get_u64(pass, "verify_round").unwrap();
    let checkpoint = dir.join(format!("site-ladders-{round}.json"));
    let first =
        json::parse(&fs::read(checkpoint).unwrap()).unwrap().get("site_ladders").unwrap().clone();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    Trial { summary, first, patch }
}

impl Trial {
    fn moved(&self, source: &str, rung: u64) {
        let map = report(&self.summary);
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"));
        assert_eq!(get_u64(map, "unoffered"), Some(0));
        assert!(rows(map, "pins").is_empty());
        confirmed(at(map, source.find("legacy::pick").unwrap()), rung);
        assert_eq!(self.patch.matches("acme::pick(x)").count(), 1, "{}", self.patch);
    }

    fn unoffered(&self, source: &str) -> &Value {
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("base_verified"));
        assert!(self.patch.is_empty(), "{}", self.patch);
        assert_eq!(get_u64(&self.first, "unoffered"), Some(1));
        let site = at(&self.first, source.find("legacy::pick").unwrap());
        assert_eq!(get_u64(site, "candidates"), Some(0));
        assert_eq!(get_u64(site, "rung"), Some(0));
        site
    }
}

fn accepted(macros: &str) {
    let source = format!("{PICK}{macros}{CALL}{USE}");
    let run = trial(&source, &[]);
    run.moved(&source, 1);
    assert!(run.patch.contains("CHECK(acme::pick(x))"));
}

#[test]
fn wp527_two_deliveries_share_one_write() {
    accepted("#define CHECK(c) ((c) + (c))\n");
}

#[test]
fn wp527_forwarded_argument_keeps_its_invocation_tokens() {
    accepted("#define CHECK(c) NEXT(c)\n#define NEXT(x) (x)\n");
}

#[test]
fn wp527_variadic_argument_can_reroot() {
    accepted("#define CHECK(...) (__VA_ARGS__)\n");
}

#[test]
fn wp527_two_readers_share_one_header_write() {
    let header = format!("{PICK}{CHECK}{CALL}");
    let run = trial(
        "#include \"a.h\"\nint m() { return call(1); }\n",
        &[("a.h", &header), ("b.cpp", "#include \"a.h\"\nint b() { return call(1); }\n")],
    );
    assert_eq!(rows(&run.summary, "units").len(), 2);
    run.moved(&header, 1);
}

// The first use still binds to the moved template. A block-scope namespace
// alias changes the second use alone, with both expressions well formed.
fn shadow(second: &str) {
    let source = format!(
        r"{PICK}namespace Other {{ template<class T> int pick(T x) {{ return 77; }} }}
#define NEXT(x) (x)
#define CHECK(c) do {{ (void)(c); {second} }} while(false)
template<class T> int call(T x) {{ CHECK(legacy::pick(x)); }}
{USE}"
    );
    let run = trial(&source, &[]);
    let site = at(&run.first, source.find("legacy::pick").unwrap());
    let [vote] = rows(site, "refutations") else { panic!("{site:?}") };
    assert_eq!(get_str(vote, "reason"), Some("binding"));
    assert_eq!(get_u64(vote, "rung"), Some(1));
    assert_eq!(get_str(site, "comparison"), Some("refuted"));
    run.moved(&source, 2);
    assert!(run.patch.contains("CHECK(::acme::pick(x))"), "{}", run.patch);
}

#[test]
fn wp527_one_wrong_delivery_refutes_the_entire_write() {
    shadow("{ namespace acme = Other; return (c); }");
}

#[test]
fn wp527_nested_delivery_can_refute_the_write() {
    shadow("{ namespace acme = Other; return NEXT(c); }");
}

#[test]
fn wp527_unevaluated_delivery_can_refute_the_write() {
    shadow("{ namespace acme = Other; return sizeof(c); }");
}

#[test]
fn wp527_discarded_delivery_can_refute_the_write() {
    shadow("if constexpr(false) { namespace acme = Other; return (c); } return 0;");
}

#[test]
fn wp527_stringized_argument_keeps_its_own_verdict() {
    let source =
        format!("{PICK}int log(const char *);\n#define CHECK(c) (log(#c), (c))\n{CALL}{USE}");
    let run = trial(&source, &[]);
    let site = run.unoffered(&source);
    assert!(rows(site, "classes").contains(&Value::Str("stringized".into())));
}

#[test]
fn wp527_replacement_list_tokens_are_not_an_argument_write() {
    let call = CALL.replace("legacy::pick", "OTHER");
    let source = format!("{PICK}#define OTHER legacy::pick\n{CHECK}{call}{USE}");
    let run = trial(&source, &[]);
    let site = run.unoffered(&source);
    assert_eq!(rows(site, "classes"), [Value::Str("spell_rejected".into())]);
}

#[test]
fn wp527_pasted_root_is_not_an_argument_write() {
    let call = CALL.replace("legacy::pick", "JOIN(leg,acy)::pick");
    let source = format!("{PICK}{CHECK}#define JOIN(a,b) a##b\n{call}{USE}");
    let run = trial(&source, &[]);
    let site = at(&run.first, source.find("CHECK(JOIN").unwrap());
    assert_eq!(rows(site, "classes"), [Value::Str("pasted".into())]);
    assert_eq!(get_u64(site, "candidates"), Some(0));
    assert!(run.patch.is_empty(), "{}", run.patch);
}

#[test]
fn wp527_named_anchor_keeps_the_ordinary_proposal() {
    let source = format!("{PICK}{CHECK}int call(int x) {{ return CHECK(legacy::pick(x)); }}\n");
    let run = trial(&source, &[]);
    let site = at(&run.first, source.find("legacy::pick").unwrap());
    assert_eq!(rows(site, "classes"), [Value::Str("proposed".into())]);
    assert_eq!(get_u64(site, "candidates"), Some(1));
    assert_eq!(get_u64(site, "rung"), Some(1));
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"));
    assert!(run.patch.contains("CHECK(acme::pick(x))"));
}
