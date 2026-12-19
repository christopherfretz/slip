//! A substitution key's root is read for its left-out facts as the run
//! built it (Kiln §18.14.13, `KeySpelling::root`), not from the canonical
//! root (`spec/digest-kinds.md` §4.4 "Spellings", rule 3 (d)).
//!
//! libstdc++ 14's `std::visit` forms the alias key `__visit_result_t`.
//! Its canonical root holds `variant_alternative<0, ...>`, a class
//! specialisation whose canonical argument is a converted value, with an
//! operand-less `decltype` inside it. Read from that root, the unit is
//! `spelling/converted-argument` and `spelling/decltype` in both images,
//! and the outcome tier refuses it (R3: no W1 cause). The root as built
//! spells the same positions through the alias specialisations
//! (`__get_t<0, _Variants>`), whose arguments are written, so the unit
//! keeps only the W1 causes and a namespace move that does not touch the
//! visit verifies at the outcome tier.

use super::{Fixture, assert_verdict, declare, get, image, u64_at};

const PRE: &str = "#include <variant>
namespace llvm {
inline int g() { return 1; }
}
struct Vis {
  int operator()(int) const { return 0; }
};
int use() {
  std::variant<int> v;
  return std::visit(Vis{}, v) + llvm::g();
}
";

#[test]
fn visit_result_alias_root_reaches_the_outcome_tier() {
    let variant = std::fs::read_to_string("/usr/include/c++/14/variant")
        .expect("libstdc++ 14 headers missing at /usr/include/c++/14");
    assert!(variant.contains("using __visit_result_t"), "the shape this test needs");

    let f = Fixture::new("visit-built-root");
    f.write("s/t.cpp", PRE);
    f.write("post/t.cpp", &PRE.replace("llvm", "mason"));
    f.db(&["t.cpp"]);
    let out = f.slip(&["plan", "--db", "cdb.json", "--store", "store", "--closed-world"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let plan = out.value("plan").unwrap().to_owned();
    let parse = f.slip(&["parse", "--plan", &plan, "--store", "store", "-j", "2"]);
    assert_eq!(parse.code(), Some(0), "{parse:?}");

    let mut roots = Vec::new();
    let img = image(&f, &mut roots);
    f.write("rules.txt", "relocate llvm => :: mason\n");
    let mut args = img.clone();
    args.extend(["--owned", "s"]);
    let declaration = declare(&f, &plan, "rules.txt", &args);
    assert_eq!(declaration.code(), Some(0), "{declaration:?}");

    let mut args = img;
    args.extend(["--declared", "d.decl", "--findings", "100000"]);
    let (out, report) = f.verify_report(&plan, &args);
    // Indeterminate units stay (libstdc++'s W1 substitution causes), so
    // the strict verdict is not verified; the outcome tier certifies.
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(get(&report, "closed_world_effective"), &slip_model::json::Value::Bool(true));
    assert_eq!(u64_at(&report, "observers.verified_by_outcome"), 1, "{out:?}");
    assert_eq!(get(&report, "outcome_verdict").as_str(), Some("verified_by_outcome"), "{out:?}");
    assert!(
        !out.stdout.contains("__visit_result_t"),
        "no finding names the visit result alias:\n{}",
        out.stdout
    );
}
