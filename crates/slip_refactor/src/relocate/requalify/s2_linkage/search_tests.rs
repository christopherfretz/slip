//! The search for the movers in a linkage name (WP-1004): each program is asked of
//! the front end's record and of the trial moves, and the two have to agree.
use super::*;
use crate::case_scratch::Scratch;
use slip_kiln::{ParseOptions, tree::Tree};

/// What the search says of one declaration.
#[derive(Debug, PartialEq, Eq)]
struct Said {
    culprits: Vec<String>,
    /// Why the record left the row to the trial moves.
    open: Vec<&'static str>,
}

fn said(culprits: &[&str]) -> Said {
    Said { culprits: culprits.iter().map(|&c| c.to_owned()).collect(), open: Vec::new() }
}

struct Answers {
    rows: Vec<Said>,
    whole: bool,
    plans: usize,
}

/// Moves `movers` of `legacy` to `acme` in `source` and asks for each of `staying`,
/// named as `display_name` begins. The cross-check is on for every row.
fn ask(tag: &str, source: &str, movers: &[&str], staying: &[&str]) -> Answers {
    ask_with(tag, source, true, movers, staying)
}

/// [`ask`], where `written` says whether the front end keeps its record of names.
fn ask_with(tag: &str, source: &str, written: bool, movers: &[&str], staying: &[&str]) -> Answers {
    let scratch = Scratch::in_test_root_or_temp(&format!("wp1004-{tag}")).unwrap();
    let tree = Tree::new(&scratch, "roots", &[("a.cpp", source.as_bytes())]).unwrap();
    let observer = tree.observer("a.cpp", "c++20", &[]);
    let mut options = ParseOptions::default();
    options.written = written;
    options.pp_record = true;
    let (_, ran) = tree
        .parse(&observer, &options, |unit| {
            assert_eq!(unit.errors(), 0, "{tag}");
            let (ast, sm) = (unit.ast(), unit.sm());
            let find = |name: &str| {
                let of = |d: &DeclId| {
                    let shown = display_name(ast, *d);
                    shown == name || shown.starts_with(&format!("{name}("))
                };
                let d = ast.decls.ids().find(of);
                d.unwrap_or_else(|| panic!("{tag}: no {name}"))
            };
            let mut moving: Vec<DeclId> = movers
                .iter()
                .map(|name| {
                    let d = find(name);
                    ast.entity_key(ast.described_template(d).unwrap_or(d))
                })
                .collect();
            moving.sort_unstable();
            let rename = NamespaceRename { from: &["legacy"], to: &["acme"] };
            let unmoved = DeclIdentityMove::new(ast, sm, rename, &[], &[]).unwrap();
            let mut search = Search::new(unit, rename, &moving, &[]);
            let mut compared = Compared::with_file(PathBuf::new());
            let firsts: Vec<DeclId> = staying.iter().map(|name| ast.first(find(name))).collect();
            let mut keys = Vec::new();
            for &first in &firsts {
                let pre = unmoved.declaration_key(first).unwrap();
                let same = |w: &DeclIdentityMove<'_>| w.declaration_key(first) == Ok(pre.clone());
                let settled = search.whole.as_ref().is_some_and(same);
                keys.push((first, (!settled).then_some(pre)));
            }
            search.name(keys.iter().filter(|(_, pre)| pre.is_some()).map(|&(first, _)| first));
            let mut rows = Vec::new();
            for (first, pre) in keys {
                let Some(pre) = pre else {
                    rows.push(said(&[]));
                    continue;
                };
                search.tally.open.clear();
                let found = compared.culprits(&mut search, first, &pre);
                rows.push(Said {
                    culprits: found.into_iter().map(|d| display_name(ast, d)).collect(),
                    open: search.tally.open.keys().copied().collect(),
                });
            }
            assert_eq!(compared.differ, [], "{tag}: the record and the trial moves disagree");
            Answers { rows, whole: search.whole.is_some(), plans: search.tally.plans }
        })
        .unwrap();
    ran.unwrap()
}

/// `spec/landed/migrate/WP-1004.md` §1: a function that is only declared has a row,
/// and the row names the moving class of its parameter. Three moves are
/// prepared: the whole one, that of `Other`, and that of `Tag`.
#[test]
fn a_declared_function_names_its_moving_parameter() {
    let source = "namespace legacy {
        struct Tag {}; struct Other {};
        void take(const Tag &);
        void plain(int);
    }";
    let got = ask(
        "parameter",
        source,
        &["legacy::Tag", "legacy::Other"],
        &["legacy::take", "legacy::plain"],
    );
    assert!(got.whole);
    assert_eq!(got.rows, [said(&["legacy::Tag"]), said(&[])]);
    assert_eq!(got.plans, 3);
}

/// §1: the argument of a staying class template, and a moving class template.
#[test]
fn a_declared_function_names_moving_templates_and_arguments() {
    let source = "namespace legacy {
        struct Arg {}; struct Other {};
        template <class T> struct Stay {};
        template <class T> struct Goes {};
        void by_argument(Stay<Arg>);
        void by_template(Goes<int>);
        void by_both(Goes<Arg> *, Stay<Goes<int>>);
    }";
    let got = ask(
        "template",
        source,
        &["legacy::Arg", "legacy::Goes", "legacy::Other"],
        &["legacy::by_argument", "legacy::by_template", "legacy::by_both"],
    );
    assert!(got.whole);
    assert_eq!(
        got.rows,
        [said(&["legacy::Arg"]), said(&["legacy::Goes"]), said(&["legacy::Arg", "legacy::Goes"])]
    );
    assert_eq!(got.plans, 4);
}

/// §1: a hidden friend, and a member function and a constructor of a staying class.
#[test]
fn friends_and_members_name_their_moving_parameters() {
    let source = "namespace legacy {
        struct Tag {};
        struct Host {
            Host(Tag);
            void member(Tag *) const;
            void other(int);
            friend void hidden(Host, Tag);
        };
    }";
    let got = ask(
        "members",
        source,
        &["legacy::Tag"],
        &["legacy::Host::Host", "legacy::Host::member", "legacy::Host::other", "legacy::hidden"],
    );
    assert!(got.whole);
    let tag = || said(&["legacy::Tag"]);
    assert_eq!(got.rows, [tag(), tag(), said(&[]), tag()]);
    assert_eq!(got.plans, 3);
}

/// §1: a namespace in a name is no mover, whatever moves out of it.
#[test]
fn a_namespace_prefix_names_no_mover() {
    let source = "namespace legacy { namespace inner {
        struct Goes {}; struct Stays {};
    }
        void prefix(inner::Stays);
        void member(inner::Goes);
    }";
    let got =
        ask("prefix", source, &["legacy::inner::Goes"], &["legacy::prefix", "legacy::member"]);
    assert!(got.whole);
    assert_eq!(got.rows, [said(&[]), said(&["legacy::inner::Goes"])]);
    assert_eq!(got.plans, 3);
}

/// §1: a name with C language linkage holds no declaration.
#[test]
fn a_c_name_names_no_mover() {
    let source = "namespace legacy {
        struct Tag {};
        extern \"C\" void c_take(Tag *);
        void take(Tag *);
    }";
    let got = ask("c", source, &["legacy::Tag"], &["legacy::c_take", "legacy::take"]);
    assert!(got.whole);
    assert_eq!(got.rows, [said(&[]), said(&["legacy::Tag"])]);
}

/// §2: where the front end refuses the whole move, a mover that cannot move alone
/// is no culprit, as before. Only the movers in the names are tried.
#[test]
fn a_refused_move_tries_only_the_movers_in_the_names() {
    let source = "namespace acme { struct Clash { int there; }; }
    namespace legacy {
        struct Clash {}; struct Tag {};
        struct A {}; struct B {}; struct C {}; struct D {};
        void both(Clash, Tag);
        void clash(Clash);
        void plain(int);
        Tag result(int);
    }";
    let movers =
        ["legacy::Clash", "legacy::Tag", "legacy::A", "legacy::B", "legacy::C", "legacy::D"];
    let got = ask(
        "refused",
        source,
        &movers,
        &["legacy::both", "legacy::clash", "legacy::plain", "legacy::result"],
    );
    assert!(!got.whole);
    assert_eq!(got.rows, [said(&["legacy::Tag"]), said(&[]), said(&[]), said(&[])]);
    assert_eq!(got.plans, 4, "the whole move, that of the others, Clash and Tag");
}

/// §2: the key of a declaration holds the constraints of the templates it names. The
/// linkage name does not, so the trial moves decide.
#[test]
fn a_mover_in_a_constraint_is_found_by_trial() {
    let source = "namespace legacy {
        struct Tag {};
        template <class T> concept Good = sizeof(T) > 0;
        template <Good T> struct Stay {};
        void constrained(Stay<int>);
        void mixed(Stay<int>, Tag);
    }";
    let got = ask(
        "constraint",
        source,
        &["legacy::Tag", "legacy::Good"],
        &["legacy::constrained", "legacy::mixed"],
    );
    assert!(got.whole);
    let tried = |culprits| Said { open: vec!["not_in_name"], ..said(culprits) };
    assert_eq!(
        got.rows,
        [tried(&["legacy::Good"][..]), tried(&["legacy::Tag", "legacy::Good"][..])]
    );
}

/// §2: a mover in the name of one row is tried for every row, so a constraint that
/// holds it is seen although the name of its own row does not.
#[test]
fn a_mover_in_one_name_is_tried_for_every_row() {
    let source = "namespace legacy {
        struct Tag {}; struct Other {};
        template <class T> requires (sizeof(Tag) > 0) struct Stay {};
        void constrained(Stay<int>);
        void take(Tag);
        void mixed(Stay<int>, Other);
    }";
    let got = ask(
        "every-row",
        source,
        &["legacy::Tag", "legacy::Other"],
        &["legacy::constrained", "legacy::take", "legacy::mixed"],
    );
    assert!(got.whole);
    assert_eq!(
        got.rows,
        [said(&["legacy::Tag"]), said(&["legacy::Tag"]), said(&["legacy::Tag", "legacy::Other"])]
    );
}

/// §2: a row that the record does not answer is searched among all movers.
#[test]
fn a_row_without_an_answer_is_found_by_trial() {
    let source = "namespace legacy {
        struct Tag {}; struct A {}; struct B {};
        void take(Tag, B);
    }";
    let movers = ["legacy::Tag", "legacy::A", "legacy::B"];
    let got = ask_with("open", source, false, &movers, &["legacy::take"]);
    assert!(got.whole);
    let culprits = &["legacy::Tag", "legacy::B"];
    assert_eq!(got.rows, [Said { open: vec!["attribution"], ..said(culprits) }]);
}

/// §2: a mover that is in a name only for its ABI tag is no culprit by that.
#[test]
fn a_mover_in_a_name_for_its_tag_is_no_culprit() {
    let source = "namespace legacy {
        struct [[gnu::abi_tag(\"t\")]] Tagged {}; struct Tag {};
        Tagged result(Tag);
        void take(Tagged);
    }";
    let got = ask(
        "abi-tag",
        source,
        &["legacy::Tagged", "legacy::Tag"],
        &["legacy::result", "legacy::take"],
    );
    assert!(got.whole);
    assert_eq!(got.rows, [said(&["legacy::Tag"]), said(&["legacy::Tagged"])]);
}

/// §2: a mover that the front end does not let move alone, and that is in no name, is
/// left out of the move of the others.
#[test]
fn a_mover_that_cannot_move_and_is_in_no_name_is_left_out() {
    let source = "namespace acme { struct Clash { int there; }; }
    namespace legacy {
        struct Clash {}; struct Tag {}; struct A {};
        void take(Tag);
    }";
    let movers = ["legacy::Clash", "legacy::Tag", "legacy::A"];
    let got = ask("left-out", source, &movers, &["legacy::take"]);
    assert!(!got.whole);
    assert_eq!(got.rows, [said(&["legacy::Tag"])]);
    assert_eq!(got.plans, 5, "the whole move, the others twice, Clash and Tag");
}
