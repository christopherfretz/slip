//! WP-993: class template argument deduction with a constrained template of the moving
//! namespace (`spec/landed/migrate/WP-993.md`). The front end records the constraint of
//! a deduction guide that it made itself, so the guide has a key. It had an ownership
//! entry as a unit of its own too, and no members fact holds a unit without text: the
//! fold ended the run. The guide goes where the template goes that it deduces.
use super::conflict_list::{entities, items, what};
use super::one_pass::by_compiler;
use super::unplaced_ends::published_right;
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_to_end;
use super::*;

const STANDARD: &str = "gnu++23";
const ENGINE: &[&str] = &[
    "--placement-assumptions",
    "--judged-control",
    "--outcome-digest",
    "only",
    "--unlisted-readonly",
];

const SINK: &str = "template <typename S> concept Sink = requires(S s, int v) { s.put(v); };\n";
const WRITER: &str = "template <Sink S> class Writer { public: explicit Writer(S& s) : sink_(s) {} \
                      void write(int v) { sink_.put(v); } private: S& sink_; };\n";
const COUNTER: &str = "struct Counter { int n = 0; void put(int v) { n += v; } };\n";
const USE: &str = "legacy::proj::Writer w(c); w.write(1);";
const ALIAS: &str = "template <Sink S> using W = Writer<S>;\n";
const RUN: &str = "int run() { Counter c; Writer w(c); w.write(1); return c.n == 1 ? 0 : 1; }\n";
const CALL_RUN: &str = "int main() { return legacy::proj::run(); }\n";

/// `body` in the moving namespace, after the concept.
fn moving(body: &str) -> String {
    format!("#include <concepts>\nnamespace legacy::proj {{\n{SINK}{body}}}\n")
}

/// [`moving`], then `Counter` and a `main` that is 0 when `used` puts `sum` into `c`.
fn program(body: &str, used: &str, sum: i32) -> String {
    let main = format!("int main() {{ Counter c; {used} return c.n == {sum} ? 0 : 1; }}\n");
    [&moving(body), COUNTER, &main].concat()
}

fn unconstrained() -> String {
    WRITER.replace("<Sink S>", "<typename S>")
}

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
}

impl Ran {
    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// Nothing is published, for one cause: its class, kind, label, what it blocks, and
    /// the entity it names first.
    fn cause(&self) -> ([String; 4], String) {
        assert_eq!((self.code, self.stop()), (1, "conflicts"), "{}", self.said);
        assert!(!self.said.contains("unit_unknown"), "{}", self.said);
        assert!(!self.root.join("final.patch").exists());
        let list = fs::read(self.root.join("rounds/conflicts.json")).unwrap();
        let list = json::parse(&list).unwrap();
        let [item] = items(&list) else { panic!("one cause: {list:?}") };
        (what(item).map(str::to_owned), entities(item)[0][0].to_owned())
    }
}

fn run(name: &str, policy: &str, files: &[(&str, &str)]) -> Ran {
    let root = test_root(&format!("made-guide-{name}"));
    let rounds = root.join("rounds");
    let options = [ENGINE, &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let parse = (&options[..], STANDARD);
    let (code, said, summary) =
        run_to_end(&root, "40", files[0].1, policy, &files[1..], parse, |_| ());
    Ran { root, code, said, summary }
}

/// The run publishes: every owned file has the new name in place of the old one and is
/// else as it was, and the program returns 0 before and after with both compilers.
fn is_published(name: &str, files: &[(&str, &str)]) -> Ran {
    let ran = run(name, "", files);
    assert_eq!((ran.code, ran.stop()), (0, "refusal_free"), "{name}: {}", ran.said);
    let units: Vec<_> =
        files.iter().map(|f| f.0).filter(|f| f.strip_suffix(".cpp").is_some()).collect();
    assert_eq!(value_of(&ran.root, "src", &units, STANDARD), 0, "{name}");
    apply(&ran.root);
    assert_eq!(value_of(&ran.root, "src", &units, STANDARD), 0, "{name}");
    for (file, text) in files.iter().filter(|(file, _)| !file.starts_with("dep/")) {
        let image = fs::read_to_string(ran.root.join("src").join(file)).unwrap();
        assert_eq!(image, text.replace("legacy", "acme"), "{name} {file}");
    }
    ran
}

/// The two programs that ended the run.
#[test]
fn a_constrained_template_used_through_deduction_moves() {
    let inside = format!(
        "#include <concepts>\nnamespace legacy::proj {{\n{COUNTER}{SINK}{WRITER}{RUN}}}\n{CALL_RUN}"
    );
    for (name, source) in [("outside", program(WRITER, USE, 1)), ("inside", inside)] {
        let ran = is_published(name, &[("m.cpp", &source)]);
        // The records decide the reader, and so does the digest. Not over the records.
        let decided = ["decided_by_records", "decided_by_digest", "decided_by_digest_over_records"];
        assert_eq!(decided.map(|key| get_u64(&ran.summary, key)), [Some(1), Some(1), Some(0)]);
    }
}

/// Published before WP-993 too, with the bytes that [`is_published`] asks for: without a
/// constraint nothing gives the guide a key, and without deduction there is no guide.
#[test]
fn without_a_constraint_or_without_deduction_nothing_changes() {
    is_published("unconstrained", &[("m.cpp", &program(&unconstrained(), USE, 1))]);
    let written = USE.replace("Writer w", "Writer<Counter> w");
    is_published("written-argument", &[("m.cpp", &program(WRITER, &written, 1))]);
}

/// Every way the front end comes to a guide that has a constraint.
#[test]
fn every_guide_that_the_front_end_makes_goes_with_its_template() {
    let free = unconstrained();
    let requires = WRITER.replace("<Sink S>", "<typename S> requires Sink<S>");
    let constructor = free.replace(
        "explicit Writer(S& s) : sink_(s) {}",
        "template <Sink U> Writer(S& s, U& u) : sink_(s) { u.put(0); }",
    );
    let two = WRITER
        .replace("<Sink S>", "<Sink S, typename T = int>")
        .replace("void write", "Writer(S& s, T t) : sink_(s) { s.put(t); } void write");
    let member = format!("struct Outer {{ {} }};\n", WRITER.replace("Writer", "Inner"));
    let use_alias = USE.replace("Writer", "W");
    let guide = "template <Sink S> Writer(S&, int) -> Writer<S>;\n";
    // A guide that is formed from a written one. No text declares it.
    let formed = format!("{free}template <Sink S> Writer(S&) -> Writer<S>;\n{ALIAS}");
    for (name, body, used, sum) in [
        ("requires-clause", requires, USE, 1),
        ("constructor-template", constructor, "legacy::proj::Writer w(c, c); w.write(1);", 1),
        (
            "copy-candidate",
            WRITER.to_owned(),
            "legacy::proj::Writer w(c); legacy::proj::Writer w2(w); w2.write(1);",
            1,
        ),
        ("alias", format!("{free}{ALIAS}"), &use_alias, 1),
        ("alias-of-constrained", format!("{WRITER}{ALIAS}"), &use_alias, 1),
        ("alias-of-written-guide", formed, &use_alias, 1),
        (
            "aggregate",
            "template <Sink S> struct Agg { S& s; };\n".to_owned(),
            "legacy::proj::Agg a{c}; a.s.put(1);",
            1,
        ),
        ("written-guide-beside", format!("{WRITER}{guide}"), USE, 1),
        ("two-constructors", two, &format!("{USE} legacy::proj::Writer x(c, 2);"), 3),
        ("member-template", member, "legacy::proj::Outer::Inner x(c); x.write(1);", 1),
    ] {
        is_published(name, &[("m.cpp", &program(&body, used, sum))]);
    }
}

/// A guide that the source writes is text. It is a unit, and the plan moves it.
#[test]
fn a_written_guide_is_still_a_unit() {
    let class = unconstrained().replace(
        "explicit Writer(S& s) : sink_(s) {}",
        "template <Sink U> explicit Writer(U& u) : sink_(u) {}",
    );
    let body = format!("{class}template <Sink U> Writer(U&) -> Writer<U>;\n");
    is_published("written-guide", &[("m.cpp", &program(&body, USE, 1))]);
}

#[test]
fn two_sources_deduce_one_template_of_a_header() {
    let header = format!("#pragma once\n{}{COUNTER}", moving(WRITER));
    let main = format!(
        "#include \"w.h\"\nvoid other(Counter&);\n\
         int main() {{ Counter c; {USE} other(c); return c.n == 3 ? 0 : 1; }}\n"
    );
    let other = "#include \"w.h\"\n\
                 void other(Counter& c) { legacy::proj::Writer w(c); w.write(2); }\n";
    is_published("two-sources", &[("m.cpp", &main), ("w.h", &header), ("b.cpp", other)]);
}

/// The template is in a read-only header, so it stays, and so does what the front end
/// makes for it. The use in the moving namespace gets the path to it.
#[test]
fn a_template_of_a_read_only_header_stays() {
    let header = format!("#pragma once\n{}", moving(WRITER));
    let main =
        format!("#include \"dep/w.h\"\n{COUNTER}namespace legacy::proj {{\n{RUN}}}\n{CALL_RUN}");
    let ran = run("read-only", "", &[("m.cpp", &main), ("dep/w.h", &header)]);
    assert_eq!((ran.code, ran.stop()), (0, "refusal_free"), "{}", ran.said);
    assert_eq!(value_of(&ran.root, "src", &["m.cpp"], STANDARD), 0);
    apply(&ran.root);
    assert_eq!(value_of(&ran.root, "src", &["m.cpp"], STANDARD), 0);
    let image = fs::read_to_string(ran.root.join("src/m.cpp")).unwrap();
    let expected = main.replace("legacy", "acme").replace(" Writer w", " ::legacy::proj::Writer w");
    assert_eq!(image, expected);
}

/// The guide of a read-only alias template, formed from a guide that owned code writes.
/// The written one is text and stays with its class template; the formed one stays with
/// the alias. Published before WP-993 with the same bytes.
#[test]
fn a_guide_formed_for_a_read_only_alias_stays() {
    let guide = "template <Sink S> Writer(S&) -> Writer<S>;";
    let class = unconstrained().replace("S& s)", "S& s, int = 0)");
    let header = format!("#pragma once\n{}", moving(&format!("{class}{ALIAS}")));
    let main = format!(
        "#include \"dep/w.h\"\n{COUNTER}namespace legacy::proj {{\n{guide}\n\
         inline int one() {{ return 1; }}\n}}\n\
         int main() {{ Counter c; legacy::proj::W w(c); w.write(legacy::proj::one()); \
         return c.n == 1 ? 0 : 1; }}\n"
    );
    let ran = run("read-only-alias", "", &[("m.cpp", &main), ("dep/w.h", &header)]);
    assert_eq!((ran.code, ran.stop()), (0, "refusal_free"), "{}", ran.said);
    assert_eq!(value_of(&ran.root, "src", &["m.cpp"], STANDARD), 0);
    apply(&ran.root);
    assert_eq!(value_of(&ran.root, "src", &["m.cpp"], STANDARD), 0);
    let kept = format!("}} namespace legacy::proj {{ {guide} }} namespace acme::proj {{");
    let expected = main
        .replace("namespace legacy::proj {", "namespace acme::proj {")
        .replace(guide, &kept)
        .replace("legacy::proj::one", "acme::proj::one");
    assert_eq!(fs::read_to_string(ran.root.join("src/m.cpp")).unwrap(), expected);
}

/// A template that a steps file keeps: the guide stays with it, and the concept moves. The
/// run ends as it does for the same program without deduction. The digest is equal, and the
/// row of the operands has no known place (`spec/landed/migrate/WP-1104.md`).
#[test]
fn a_guide_stays_with_a_template_that_is_declared_to_stay() {
    let written = USE.replace("Writer w", "Writer<Counter> w");
    for (name, used) in [("deduced", USE), ("written", &written)] {
        let source = program(WRITER, used, 1);
        let at = format!("stay-{name}");
        let stays = "stay legacy::proj::Writer\n";
        let ran = run(&at, stays, &[("m.cpp", &source)]);
        let class = WRITER.trim_end();
        let qualified = class.replace("<Sink S>", "<::acme::proj::Sink S>");
        let patch = [
            "-namespace legacy::proj {",
            "+namespace acme::proj {",
            &format!("-{class}"),
            &format!("+}} namespace legacy::proj {{ {qualified} }} namespace acme::proj {{"),
        ];
        published_right((&at, &ran.root), STANDARD, "m.cpp", &patch, 0);
        // The compiled comparison needs the place, and refuses.
        let _judge = by_compiler();
        let ran = run(&format!("{at}-by-compiler"), stays, &[("m.cpp", &source)]);
        let cause = ["proof", "DerivedChanged", "gap", "refused"].map(str::to_owned);
        assert_eq!(ran.cause(), (cause, "legacy::proj::Writer::<operands>".to_owned()));
    }
}

/// The guide of an alias template that moves, for a class template that stays. The guide
/// goes with the alias, so there is a plan, and the digest is equal.
#[test]
fn an_alias_that_leaves_its_template_behind_has_a_plan() {
    let header = format!("#pragma once\n{}", moving(WRITER));
    let main = format!(
        "#include \"dep/w.h\"\n{COUNTER}namespace legacy::proj {{\n{ALIAS}}}\n\
         int main() {{ Counter c; legacy::proj::W w(c); w.write(1); return c.n == 1 ? 0 : 1; }}\n"
    );
    let at = "alias-leaves";
    let files = [("m.cpp", &*main), ("dep/w.h", &*header)];
    let ran = run(at, "", &files);
    let used = main.lines().last().unwrap();
    let patch = [
        "-namespace legacy::proj {",
        "-template <Sink S> using W = Writer<S>;",
        "+namespace acme::proj {",
        "+template <::legacy::proj::Sink S> using W = ::legacy::proj::Writer<S>;",
        &format!("-{used}"),
        &format!("+{}", used.replace("legacy", "acme")),
    ];
    published_right((at, &ran.root), STANDARD, "m.cpp", &patch, 0);
    // The compiled comparison needs the place, and refuses.
    let _judge = by_compiler();
    let cause = ["proof", "DerivedChanged", "gap", "refused"].map(str::to_owned);
    let ran = run(&format!("{at}-by-compiler"), "", &files);
    assert_eq!(ran.cause(), (cause, "acme::proj::W::<operands>".to_owned()));
}
