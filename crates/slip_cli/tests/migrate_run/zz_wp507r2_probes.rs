//! Review probes, round 2: the cut-short reader shape through every driver.
use super::*;

const HEADER: &str = "namespace legacy { struct fltSemantics; struct APFloat { static const legacy::fltSemantics &read(); }; }
namespace legacy { int myfunc(); }
using legacy::fltSemantics;
const fltSemantics *get();
";
const OTHER: &str = "namespace legacy { int myfunc(){return 0;} }
#define XX(x) (#x, x)
inline int useIt() { return XX(legacy::myfunc()); }
";

fn reader() -> String {
    format!(
        "#include \"hook.h\"\n#define XX(x) (#x, x)\nstatic void more(){{\n{}}}\n",
        "XX(legacy::myfunc());\n".repeat(21)
    )
}

fn show(tag: &str, flags: &[&str]) -> (String, Value) {
    let reader = reader();
    let (patch, summary) = compare(tag, &reader, OTHER, "", Some(HEADER), Some(&reader), flags);
    let refutations = summary.get("refutations").and_then(Value::as_array).map_or(0, |a| a.len());
    let sides = summary.get("sides").unwrap();
    eprintln!(
        "ZZ {tag}: stop={:?} refutations={refutations} movers={} stayers={} qualified_type={} using={}",
        get_str(&summary, "stop_reason"),
        rows(sides, "movers").len(),
        rows(sides, "stayers").len(),
        patch.contains("static const acme::fltSemantics &read()"),
        patch.contains("+using acme::fltSemantics;"),
    );
    for r in summary.get("refutations").and_then(Value::as_array).into_iter().flatten() {
        eprintln!("ZZ {tag}: refutation {r:?}");
    }
    (patch, summary)
}

#[test]
fn zz_wp507r2_cut_short_shape_without_ladders() {
    show("zz-cut-short-plain", &[]);
    show("zz-cut-short-judge", &["--judge-rounds", "4"]);
    show("zz-cut-short-ladder", &["--site-ladders", "--judge-rounds", "4"]);
}
