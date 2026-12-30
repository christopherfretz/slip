//! WP-1027 (`spec/model.md` §8.7): the name of a function is longer than a text of a shard
//! may be, and the function has a name-derived string, so verify writes a note with its name.
use slip_model::Status;
use slip_model::formats::MESSAGE_MAX;
use slip_model::verdict::VerdictKind;

use super::conflict_list::{items, what};
use super::could_find_rows::first_shard;
use super::emitted_images::Ran;
use super::equal_undecided::{Case, compilers};
use super::*;

/// The one pass, as a user runs it.
const ONE_PASS: [&str; 6] = [
    "--closed-world",
    "--judged-control",
    "--outcome-digest",
    "only",
    "--rounds-dir",
    "ROOT/rounds",
];

/// `Each` nested once for each of `types`, each time over the list of all of them. Its
/// function returns its own name.
fn nested(tag: &str, types: &[String]) -> Case {
    let classes: Vec<_> = types.iter().map(|name| format!("struct {name} {{}};")).collect();
    let step = |(i, name)| format!("using Step{} = Each<All, {name}, Step{i}>;", i + 1);
    let steps: Vec<_> = types.iter().enumerate().map(step).collect();
    let main = format!(
        "namespace legacy {{
{}
struct End {{}};
template <class... T> struct List {{}};
template <class L, class T, class Rest> struct Each {{
  static const char *said() {{ return __PRETTY_FUNCTION__; }}
}};
using All = List<{}>;
using Step0 = End;
{}
}}
int main() {{ return legacy::Step{}::said()[0] == 0; }}
",
        classes.join("\n"),
        types.join(", "),
        steps.join("\n"),
        types.len()
    );
    Case::new(tag, &[("m.cpp", &main)])
}

/// The key and the name of each instantiated function of the plan.
fn functions(ran: &Ran) -> Vec<(String, String)> {
    let mut units = proc::program(env!("CARGO_BIN_EXE_slip"));
    units.args(["units", "--plan", get_str(&ran.summary, "plan").unwrap(), "--fields"]);
    let out = units.arg("--store").arg(ran.root.join("store")).output().unwrap();
    assert!(out.status.success(), "{}: {}", ran.at, String::from_utf8_lossy(&out.stderr));
    let out = String::from_utf8(out.stdout).unwrap();
    // unit, key, kind, class, flags, designator, file, name
    let fields = out.lines().map(|line| line.split('\t').collect::<Vec<_>>());
    let made = fields.filter(|f| f[2] == "function" && f[3] == "derived");
    made.map(|f| (f[1].to_owned(), f[7].to_owned())).collect()
}

/// What a run ends with: the code, the reason, and of each item of its list the class, the
/// kind and what it blocks. A label can hold a name, so it is not here.
type End = (i32, String, Vec<[String; 3]>);

fn ended(code: i32, ran: &Ran) -> End {
    let list = json::parse(&fs::read(ran.root.join("rounds/conflicts.json")).unwrap()).unwrap();
    let kinds = items(&list).iter().map(what).map(|[class, kind, _, blocks]| [class, kind, blocks]);
    let kinds = kinds.map(|item| item.map(str::to_owned)).collect();
    (code, get_str(&ran.summary, "stop_reason").unwrap().to_owned(), kinds)
}

/// The run has a verdict for the reader, and ends as with a short name: the text that the
/// program holds changes with the namespace, and nothing is published.
#[test]
fn wp1027_a_note_of_a_unit_with_a_long_name_does_not_fail_the_reader() {
    let long = |i| format!("a_type_whose_name_alone_is_not_too_long_to_be_read_{i:02}");
    let long = nested("long-note-name", &(1..=17).map(long).collect::<Vec<_>>());
    let short = nested("short-note-name", &["A", "B", "C"].map(str::to_owned));
    for compiler in compilers() {
        for standard in ["gnu++17", "gnu++23"] {
            let ends = [(&long, true), (&short, false)].map(|(case, is_long)| {
                let (code, _, ran) = case.run_beside(&compiler, standard, &ONE_PASS, "\"-c\"", &[]);
                let shard = first_shard(&ran, "/m.cpp");
                let said = (shard.outcome.status, &*shard.outcome.message);
                assert_eq!(said, (Status::Ok, ""), "{}", ran.at);
                assert_eq!(shard.verdict.unwrap().kind, VerdictKind::Verified, "{}", ran.at);

                let [(key, name)] = &functions(&ran)[..] else { panic!("{}", ran.at) };
                assert_eq!(name.len() > MESSAGE_MAX, is_long, "{}: {}", ran.at, name.len());
                let names = shard.names.unwrap();
                assert!(names.units.iter().any(|u| u.key.to_string() == *key), "{}", ran.at);
                let [note] = &names.notes[..] else { panic!("{}: {names:?}", ran.at) };
                assert_eq!(note.key.to_string(), *key, "{}", ran.at);
                // The note has the name of the image, which is over the limit too.
                let name = name.replace("legacy::", "acme::");
                assert_eq!(name.len() > MESSAGE_MAX, is_long, "{}: {}", ran.at, name.len());
                let end = name.len().min(MESSAGE_MAX);
                assert_eq!(note.name, name[..end], "{}", ran.at);
                ended(code, &ran)
            });
            assert_eq!((ends[0].0, &*ends[0].1), (1, "conflicts"), "{}", compiler.name);
            assert!(!ends[0].2.is_empty(), "{} {standard}", compiler.name);
            assert_eq!(ends[0], ends[1], "{} {standard}", compiler.name);
        }
    }
}
