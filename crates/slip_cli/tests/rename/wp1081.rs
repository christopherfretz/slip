//! `spec/landed/verify/WP-1081.md`: which finding `others` names when it is not
//! among the located ones, and a limit of a rename to a fresh name. Work package
//! WP-1081.

use slip_model::json::Value;

use super::wp957::{End, Run};
use super::{proc, run_bounded};

const WIDGET: (&str, &str) = ("legacy::Widget", "Widget_legacy");
const CLASS: &str = "namespace acme {}\nnamespace legacy { class Widget {}; }\n";

/// §1: the finding that stops the reader is named and has its place when the run
/// locates fewer findings than there are before it. The first finding is the
/// pending default argument, in a file that sorts before that of the second, which
/// the tier refuses.
#[test]
fn wp1081_a_stopping_finding_beyond_the_located_ones_is_named() {
    let main = format!(
        "{CLASS}template<class T> void f(int = 0);\ntemplate<> void f<int>(int);\n\
         #include \"z.h\"\n\
         template<class T> concept HasElement = requires {{ typename T::element_type; }};\n\
         static_assert(!HasElement<legacy::Widget>);\n"
    );
    let header = "\ntemplate <class T> void refused(decltype([] { return 1; }));\n";
    let files = [("src/a.cpp", main.as_str()), ("src/z.h", header)];
    let end = |name: &str, locate: &str| -> End {
        let more = ["--kind", "class", "--free-in", "acme", "--locate", locate];
        let name = format!("1081-{name}");
        Run {
            name: &name,
            std: "gnu++23",
            files: &files,
            rename: WIDGET,
            more: &more,
            ..Run::default()
        }
        .end()
    };
    let why = "the tier does not accept it: R1: a finding of kind Indeterminate";
    let one = end("locate-1", "1");
    one.unreleased();
    // Only the first finding is located, and it is another one.
    let report = super::wp957::report(&one.t);
    let groups = report.get("findings").and_then(|f| f.get("groups")).and_then(Value::as_array);
    let named: Vec<&str> = groups
        .unwrap()
        .iter()
        .filter_map(|g| g.get("name")?.as_str().filter(|n| !n.is_empty()))
        .collect();
    assert!(named.len() == 1 && !named[0].contains("refused"), "{named:?}");

    assert_eq!(
        one.condition("others"),
        ["fails", why, "template <class> void refused(decltype(...))"],
        "{:?}",
        one.out
    );
    let others = one.row().get("others").unwrap();
    let file = others.get("file").and_then(Value::as_str).unwrap();
    assert!(file.ends_with("/src/z.h"), "{others:?}");
    assert_eq!(others.get("line").and_then(Value::as_u64), Some(2), "{others:?}");
    // The run that locates every finding says the same of it.
    let all = end("locate-16", "16");
    let place = |end: &End| {
        let others = end.row().get("others").unwrap();
        ["line", "column"].map(|word| others.get(word).and_then(Value::as_u64))
    };
    assert_eq!((all.condition("others"), place(&all)), (one.condition("others"), place(&one)));
}

/// §3, a known limit, of the class of the texts made from a name (name-text): the
/// text of `__PRETTY_FUNCTION__` that a constant expression reads is compared as
/// which string it is, not by the value that is computed from it. The new name is
/// longer and the rename is `verified`. The program returns 1 before and after under
/// Clang (a text of 40 characters, then 47), which is run here, and 1, then 0 under
/// GCC (59, then 66).
#[test]
fn known_limit_wp1081_a_text_of_a_name_that_is_read_at_compile_time() {
    let text = format!(
        "{CLASS}template<class T> constexpr unsigned long len() {{ \
         const char* s = __PRETTY_FUNCTION__; unsigned long n = 0; \
         while (s[n]) ++n; return n; }}\n\
         constexpr bool b = len<legacy::Widget>() < 60;\nint main() {{ return b; }}\n"
    );
    let files = [("src/a.cpp", text.as_str())];
    let run = Run {
        name: "1081-text",
        std: "gnu++23",
        files: &files,
        rename: WIDGET,
        more: &["--kind", "class", "--free-in", "acme"],
        ..Run::default()
    };
    let end = run.end();
    assert!(end.out.has_line("state verified"), "{:?}", end.out);
    end.written();
    assert_eq!(end.t.read("src/a.cpp"), text.replace("Widget", "Widget_legacy"));

    let after = value(&run, &end);
    end.t.write("src/a.cpp", &text);
    assert_eq!((value(&run, &end), after), (Some(1), Some(1)));
}

/// What the program in the tree of `end` returns, built by the reference compiler.
fn value(run: &Run<'_>, end: &End) -> Option<i32> {
    let built = run.links(&end.t);
    assert_eq!(built.code(), Some(0), "{built:?}");
    run_bounded(proc::built(&end.t.path("m"))).code()
}
