//! WP-690. The namespaces of a failed match's lookup, where the edit moves `n`
//! into an `m` that a dependency opens too (`spec/digest.md` §2.5). Each case
//! is parsed as C++20.

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::written_refs::AdlSet;

use super::attempts::failed_match;
use super::*;

/// Whether the dependency opens `m`.
const OPENS: [(bool, &str); 2] = [(true, "namespace m { }"), (false, "")];
const DEP: &str = "
template <class...> using Void = void;
template <class T, class> constexpr bool result = false;
template <class T> constexpr bool result<T, Void<decltype(pick(T{}))>> = true;
";
const MAIN: &str = "#include \"dep.h\"
namespace NS { struct X { }; }
bool use() { return result<NS::X, void>; }
";

/// What the front end says of the namespaces of the added attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Recorded {
    /// The namespace, and the class that brings it.
    Bringers,
    /// The namespaces alone.
    NoTable,
    /// An empty list for the namespace.
    EmptyList,
    /// The class too, but no set of lookup routes.
    NoRoutes,
}

/// The program with a second failed match, on the primary template, whose
/// lookup is that of the first one but for `recorded`.
fn image(opening: &str, ns: &str, rules: &RuleTable, recorded: Recorded) -> Output {
    let main = MAIN.replace("NS", ns);
    let dep = format!("{opening}{DEP}");
    let files = [("main.cpp", main.as_str()), ("dep.h", dep.as_str())];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let mut out = None;
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
        let bytes = slip_kiln::kiln::snap::to_bytes(p.ast);
        let mut ast: Ast = slip_kiln::kiln::snap::from_bytes(&bytes).expect("decode ast");
        ast.written_refs = p.ast.written_refs.clone();
        add_attempt(&mut ast, recorded);
        let read_only = |f| p.sm.file_name(f).ends_with("dep.h");
        let path = |f| p.sm.file_name(f).as_bytes().to_vec();
        let input =
            Input { ast: &ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules,
            read_only: ReadOnly::new(&read_only),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        };
        out = Some(digest(&input, &opts));
    })
    .expect("snippet parses");
    let out = out.expect("digested");
    assert!(substitution_causes(&out).is_empty(), "{:?}", causes(&out));
    assert_eq!(unit_names(&out).len(), 2);
    out
}

fn add_attempt(ast: &mut Ast, recorded: Recorded) {
    let id = failed_match(ast);
    let refs = &mut ast.written_refs;
    let key = *refs.subst_key(id);
    let root = refs.subst_root(id).to_vec();
    let mut rows = refs.subst_rows(id).to_vec();
    let [row] = rows.as_mut_slice() else { panic!("one lookup, got {rows:?}") };
    let set = refs.adl_set_of(row.adl.expect("recorded ADL set")).clone();
    let [ns] = set.namespaces() else { panic!("one namespace, got {set:?}") };
    assert_eq!(set.namespace_bringers(0), set.classes(), "the class brings it");
    let (ns, classes, enums) = ([*ns], set.classes(), set.enums());
    let set = match recorded {
        Recorded::Bringers | Recorded::NoRoutes => {
            AdlSet::with_bringers(&ns, classes, enums, &[classes])
        }
        Recorded::NoTable => AdlSet::new(&ns, classes, enums),
        Recorded::EmptyList => AdlSet::with_bringers(&ns, classes, enums, &[&[]]),
    };
    row.adl = Some(refs.intern_adl(set));
    if recorded == Recorded::NoRoutes {
        row.routes = None;
    }
    let primary = ast
        .decls
        .ids()
        .find(|&d| d != key.template && ast.decls.get(d).kind() == DeclKind::VarTemplate)
        .expect("the primary");
    refs.commit_subst_with_account(
        key.kind,
        key.outcome,
        primary,
        key.args,
        key.extra,
        &rows,
        &root,
        SubstAccountCommit {
            unaccounted: 0,
            region_decl: Some(key.template),
            failure: refs.subst_fail(id),
            ..SubstAccountCommit::default()
        },
    )
    .expect("the added attempt");
}

/// A namespace is written from the class that brings it only if the front end
/// says which class that is. Without that it is written from its own view:
/// the dependency's `m` is then a difference, and an `m` that only the edit
/// makes is none. No program is known in which the front end leaves the class
/// out, so the record is edited.
#[test]
fn a_namespace_without_a_recorded_class_keeps_its_own_view() {
    for (opens, opening) in OPENS {
        for recorded in
            [Recorded::Bringers, Recorded::NoTable, Recorded::EmptyList, Recorded::NoRoutes]
        {
            let pre = image(opening, "n", &RuleTable::empty(), recorded);
            let pair = compare(&pre, &image(opening, "m", &relocate_rule(), recorded));
            if recorded == Recorded::Bringers || !opens {
                assert_eq!(pair.kind, VerdictKind::Verified, "{recorded:?}, {opens}: {pair:?}");
                continue;
            }
            assert_eq!(pair.kind, VerdictKind::Mismatch, "{recorded:?}: {pair:?}");
            assert!(
                matches!(pair.findings.as_slice(), [(FindingKind::DerivedChanged, name)]
                    if name.starts_with(UNIT_NAME)),
                "{recorded:?}: {pair:?}"
            );
        }
    }
}

/// An operand fails in an attempt of its own, and the front end does not look
/// `hit` up. It says so on the match itself. Slip does not refuse for it, a
/// stated limit (`spec/verify.md` §4): the images that this lets through are
/// `failed_operand` of `slip_cli`'s `migrate_run`.
#[test]
fn a_lookup_behind_a_failed_attempt_is_recorded_as_not_reached() {
    let alias = "template <class U> using al = decltype(miss(U()));";
    let call = "template <class U> auto wrap(U u) -> decltype(hit(u));";
    let default =
        "template <class U, class Z = decltype(miss(U()))> struct D { using type = int; };";
    for (first, asked, behind) in [
        (alias.to_owned(), "al<T>() + hit(T())", "hit"),
        (format!("{alias}\n{call}"), "al<T>() + wrap(T())", "wrap"),
        (default.to_owned(), "(typename D<T>::type(), hit(T()))", "hit"),
    ] {
        let text = format!(
            "struct E {{ }};
{first}
template <class T, class U = void> struct X {{ static constexpr int v = 7; }};
template <class T> struct V {{ using type = void; }};
template <class T> struct X<T, typename V<decltype({asked})>::type> \
{{ static constexpr int v = 9; }};
constexpr int value = X<E>::v;
"
        );
        let files = [("main.cpp", text.as_str())];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
            let refs = &p.ast.written_refs;
            let id = failed_match(p.ast);
            assert_eq!(refs.subst_key(id).unaccounted(), Some(0), "{asked}");
            let at = |entry| {
                let (_, at) = p.sm.offset_of(refs.get(entry).range.lo).expect("written in a file");
                at as usize
            };
            let skipped = refs.subst_after_failure(id);
            let names = |name| skipped.iter().any(|&entry| text[at(entry)..].starts_with(name));
            assert!(names(&format!("{behind}(T())")), "{asked}");
        })
        .expect("snippet parses");
    }
}
