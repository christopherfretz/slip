//! WP-1113 (`spec/landed/migrate/WP-1113.md`, `spec/migrate.md` §11.8). An owned macro's body
//! names a mover by its full old name, and the macro is used inside the namespace that moves.
//! The name in the body is written with the new root there too, as it is where the macro is
//! used outside, and the comparison of the image decides.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::report;
use super::wp571_split::migrate_limited;
use super::wp636_stays::same_value;
use super::*;

const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];

const SINK: &str = "#pragma once
namespace legacy { namespace app { namespace trace { struct Sink { int n = 0; static Sink &get() { static Sink s; return s; } bool on() const { return true; } Sink &put(int v) { n += v; return *this; } }; } } }
";
const QUOTES: &str = "#pragma once
namespace legacy { namespace app { namespace quotes { struct Base { using Result = int; }; } } }
";
/// The macro is used inside the namespace that moves.
const INSIDE: &str = "#include \"trace.h\"
namespace legacy { namespace app { inline int run() { TRACE(3); return trace::Sink::get().n; } } }
int main() { return legacy::app::run() - 3; }
";
const OUTSIDE: &str = "#include \"trace.h\"
int main() { TRACE(3); return legacy::app::trace::Sink::get().n - 3; }
";
const HANDLERS_INSIDE: &str = "#include \"trace.h\"
namespace legacy { namespace app { namespace quotes { DEFINE_HANDLERS(A) } } }
int main() { return legacy::app::quotes::handleA() - 1; }
";
const HANDLERS_OUTSIDE: &str = "#include \"trace.h\"
DEFINE_HANDLERS(A)
int main() { return handleA() - 1; }
";

/// The bodies of `TRACE(v)`, each with its tag.
const BODIES: [(&str, &str); 5] = [
    (
        "p1",
        "#define TRACE(v) if (legacy::app::trace::Sink::get().on()) \\
legacy::app::trace::Sink::get().put(v)
",
    ),
    (
        "p2",
        "#define TRACE(v) \\
if (true) \\
legacy::app::trace::Sink::get().put(v)
",
    ),
    ("p3", "#define TRACE(v) if (true) legacy::app::trace::Sink::get().put(v)\n"),
    (
        "p4",
        "#define TRACE(v) \\
if (true) \\
    legacy::app::trace::Sink::get().put(v)
",
    ),
    (
        "p5",
        "#define TRACE(v) \\
if (true) \\
(void)legacy::app::trace::Sink::get().put(v)
",
    ),
];
const HANDLERS: &str = "#define DEFINE_HANDLERS(P) \\
legacy::app::quotes::Base::Result handle##P() { return 1; }
";

fn judgments(summary: &Value) -> u64 {
    get_u64(report(summary).get("judged_control").unwrap(), "judgments").unwrap()
}

/// The program is published at the first judgment and everything moves. Its value is 0 before
/// and after with each compiler. In the header only the namespace and the body change: each
/// full old name in `body` is written rooted, and nothing else.
fn published(tag: &str, head: &str, body: &str, main: &str) {
    let tag = format!("wp1113-{tag}");
    let header = format!("{head}{body}");
    let files = [("trace.h", header.as_str())];
    let run = migrate_limited("3", &["-std=c++23"], &tag, main, &files, "", &OPTIONS);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    assert_eq!(judgments(&run.summary), 1, "{tag}: {:?}", run.summary);
    assert!(run.side("stayers").is_empty(), "{tag}: {:?}", run.summary);
    let of_header = run.patch.split("--- ").find(|part| part.starts_with("trace.h\n")).unwrap();
    let lines = |mark: char| -> Vec<&str> {
        let lines = of_header.lines().skip(2).filter_map(|line| line.strip_prefix(mark));
        lines.filter(|line| !line.starts_with("namespace ")).collect()
    };
    let old: Vec<_> = body.lines().filter(|line| line.contains("legacy::")).collect();
    let new: Vec<_> = old.iter().map(|line| line.replace("legacy::", "::acme::")).collect();
    assert_eq!((lines('-'), lines('+')), (old, new.iter().map(String::as_str).collect()), "{tag}");
    same_value("c++23", &run.root, &run.summary, 0);
}

/// P1 to P5: a statement whose name does not start the body.
#[test]
fn wp1113_a_statement_used_inside_is_written() {
    for (tag, body) in BODIES {
        published(tag, SINK, body, INSIDE);
    }
}

/// P6: the return type of a function. Its pasted name is not touched.
#[test]
fn wp1113_a_declaration_used_inside_is_written() {
    published("p6", QUOTES, HANDLERS, HANDLERS_INSIDE);
}

/// K1 and K2, as before: the name starts the body, or stands in the condition alone.
#[test]
fn wp1113_a_name_that_was_written_inside_still_is() {
    published("k1", SINK, "#define TRACE(v) legacy::app::trace::Sink::get().put(v)\n", INSIDE);
    let main = INSIDE.replace("run() - 3", "run()");
    let body = "#define TRACE(v) if (legacy::app::trace::Sink::get().on()) \\\n(void)0\n";
    published("k2", SINK, body, &main);
}

/// K3, as before: the same bodies, used outside the namespace.
#[test]
fn wp1113_the_same_bodies_used_outside_are_written() {
    for (tag, body) in BODIES {
        published(&format!("k3-{tag}"), SINK, body, OUTSIDE);
    }
    published("k3-p6", QUOTES, HANDLERS, HANDLERS_OUTSIDE);
}
