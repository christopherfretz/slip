//! What a unit starts, and what its start-up leaves unproven
//! (`spec/landed/migrate/WP-631.md`): Kiln's facts of real parses, read by
//! `slip_digest::start_up`.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use slip_digest::map::{digest_unit, with_input};
use slip_digest::start_up::{StartUp, Table, Why, start_up, why};
use slip_digest::{Detail, Options, ReadOnly};
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::static_init::{StaticDestruction, StaticInit};
use slip_kiln::start_list::{NoStartList, StartEntry, StartList, StartPhase, VariableStart};
use slip_kiln::{ParseOptions, parse_observer_then, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::migrate::MigrateRule;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

/// A unit of `text`, at one standard. It lives as long as the directory.
fn observer(text: &str, file: &str, standard: &str) -> (case_scratch::Scratch, Observer) {
    let dir = case_scratch::Scratch::in_test_root_or_temp("slip-digest-start-up")
        .unwrap()
        .canonicalized()
        .unwrap();
    std::fs::write(dir.join(file), text).unwrap();
    let argv = ["clang++", &format!("-std={standard}"), "-c", file];
    let observer = Observer {
        id: Digest([5; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    (dir, observer)
}

fn options<'a>(facts: bool) -> ParseOptions<'a> {
    let mut options = ParseOptions::default();
    options.start_up = facts;
    options
}

fn rules() -> RuleTable {
    let rule = MigrateRule::parse("legacy", "acme").unwrap().to_key_rule();
    RuleTable::new(vec![rule]).unwrap()
}

/// `read` as it comes back from its bytes.
fn stored(read: &StartUp) -> StartUp {
    let mut e = Encoder::new();
    read.encode(&mut e);
    let bytes = e.into_bytes();
    let mut d = Decoder::new(&bytes);
    let back = StartUp::decode(&mut d).unwrap();
    d.finish().unwrap();
    assert_eq!(&back, read);
    back
}

/// Parses `text` and reads its start-up, at one standard.
fn read_with(text: &str, standard: &str, facts: bool) -> Result<StartUp, String> {
    Ok(read_both(text, standard, facts)?.0)
}

/// The start-up of `text` by the list that comes after the unit, and by the
/// facts of the parse alone, which have no order.
fn read_both(text: &str, standard: &str, facts: bool) -> Result<(StartUp, StartUp), String> {
    let (_dir, observer) = observer(text, "m.cpp", standard);
    let (options, rules) = (options(facts), rules());
    let (after, joined) = parse_observer_then(
        &observer,
        Phase::Map,
        0,
        options,
        |unit| with_input(unit, &<[u8]>::to_vec, |input| Table::of(input, &rules)).unwrap(),
        |table, list| table.join(&list.map_err(|e| e.to_string())?),
    )
    .unwrap();
    let (shard, read) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        with_input(unit, &<[u8]>::to_vec, |input| start_up(input, &rules)).unwrap()
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{}\n{text}", shard.outcome.message);
    assert_eq!(after.outcome.status, Status::Ok);
    let read = read.unwrap();
    assert_eq!(joined.as_ref().unwrap().is_ok(), read.is_ok());
    Ok((stored(&joined.unwrap()?), stored(&read?)))
}

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// The instantiated variables of `text` that start, and how many others.
#[track_caller]
fn starts(text: &str, instantiated: &[&str], ordinary: u64) {
    for standard in STANDARDS {
        let read = read_with(text, standard, true).unwrap();
        assert_eq!(read.instantiated().collect::<Vec<_>>(), instantiated, "{standard}\n{text}");
        assert_eq!(read.ordinary(), ordinary, "{standard}\n{text}");
    }
}

/// `text` with `legacy` moved to `acme`, or `post`, against `text`.
#[track_caller]
fn compare(pre: &str, post: Option<&str>, expected: Option<&Why>) {
    let post = post.map_or_else(|| pre.replace("legacy", "acme"), str::to_owned);
    for standard in STANDARDS {
        let read = |text: &str| read_both(text, standard, true).unwrap();
        let ((pre_list, pre_facts), (post_list, post_facts)) = (read(pre), read(&post));
        let at = format!("{standard}\n{pre}\n=>\n{post}");
        assert_eq!(why(&pre_list, &post_list).as_ref(), expected, "{at}");
        let without_order = expected.filter(|w| !matches!(w, Why::OrderChanged(_)));
        assert_eq!(why(&pre_facts, &post_facts).as_ref(), without_order, "{at}");
    }
}

#[test]
fn a_parse_without_the_facts_has_no_answer() {
    let e = read_with("int f(); int a=f();", "c++20", false).unwrap_err();
    assert_eq!(e, "the parse recorded no start-up facts");
}

const X: &str =
    "int f(); template<class T> struct X{ static int m; }; template<class T> int X<T>::m=";

#[test]
fn an_instantiated_definition_that_runs_something_starts() {
    starts(&format!("{X}f(); int u(){{ return X<int>::m; }}"), &["X<int>::m"], 0);
    starts(&format!("{X}f(); template struct X<int>;"), &["X<int>::m"], 0);
    // A template alone, and a member that nothing asks for.
    starts(&format!("{X}f(); X<int> x;"), &[], 0);
    // Nothing runs for a constant.
    starts(&format!("{X}3; int u(){{ return X<int>::m; }}"), &[], 0);
    starts("int f(); template<class T> int v=f(); int u(){ return v<int>; }", &["v<int>"], 0);
    starts(
        "int f(); template<class T> struct X{ static inline int m=f(); }; int u(){ return X<int>::m; }",
        &["X<int>::m"],
        0,
    );
}

/// An explicit specialization is written by a person, and a declaration of an
/// explicit instantiation leaves the definition to another unit.
#[test]
fn a_definition_written_in_the_source_or_made_elsewhere_is_not_instantiated_here() {
    starts(&format!("{X}f(); template<> int X<int>::m=f();"), &[], 1);
    starts(
        &format!("{X}f(); extern template struct X<int>; int u(){{ return X<int>::m; }}"),
        &[],
        0,
    );
    // Without a definition of the template, one has to come from elsewhere.
    starts(
        "template<class T> struct X{ static int m; }; int u(){ return X<int>::m; }",
        &["X<int>::m"],
        0,
    );
}

#[test]
fn a_registered_destructor_starts_something() {
    const R: &str = "struct R{ constexpr R(){} ~R(); }; ";
    starts(&format!("{R}R a;"), &[], 1);
    starts(
        &format!(
            "{R}template<class T> struct X{{ static R m; }}; template<class T> R X<T>::m; \
             R* u(){{ return &X<int>::m; }}"
        ),
        &["X<int>::m"],
        0,
    );
}

/// A variable of a function gets its value at the first call, under its own
/// guard, also in an instantiated function. It has no place in the order.
#[test]
fn thread_local_variables_count_and_those_of_a_function_do_not() {
    starts("int f(); thread_local int a=f();", &[], 1);
    starts(
        "int f(); template<class T> struct X{ static thread_local int m; }; \
         template<class T> thread_local int X<T>::m=f(); int u(){ return X<int>::m; }",
        &["X<int>::m"],
        0,
    );
    starts(
        "int f(); template<class T> int g(){ static int a=f(); thread_local int b=f(); \
         return a+b; } int u(){ static int c=f(); thread_local int d=f(); \
         return []{ static int e=f(); return e; }()+c+d+g<int>(); }",
        &[],
        0,
    );
}

#[test]
fn an_instantiated_variable_that_starts_with_another_is_order_sensitive() {
    let user = "namespace legacy{ inline int u(){ return X<int>::m; } } ";
    compare(&format!("{X}f(); {user} int a=f();"), None, Some(&Why::OrderSensitive));
    compare(&format!("{X}f(); {user} int b=X<long>::m;"), None, Some(&Why::OrderSensitive));
    // Alone, or with nothing instantiated.
    compare(&format!("{X}f(); {user}"), None, None);
    compare("int f(); namespace legacy{ int a=f(); int b=f(); }", None, None);
}

/// One image is enough.
#[test]
fn an_instantiated_start_in_one_image_is_a_finding() {
    let pre = format!("{X}f(); namespace legacy{{ struct E; }}");
    let post = format!("{X}f(); namespace acme{{ struct E; }} int u(){{ return X<int>::m; }}");
    compare(&pre, Some(&post), Some(&Why::OneImageOnly));
    compare(&post, Some(&pre), Some(&Why::OneImageOnly));
    let sensitive = format!("{post} int a=f();");
    compare(&pre, Some(&sensitive), Some(&Why::OrderSensitive));
    compare(&sensitive, Some(&pre), Some(&Why::OrderSensitive));
}

fn changed(names: &[&str]) -> Why {
    Why::NoLongerConstant(names.iter().map(|&n| n.to_owned()).collect())
}

/// An ordinary variable that is constant before the move and is not after it.
#[test]
fn a_variable_that_is_no_longer_constant_is_a_finding() {
    let f = "int f(); constexpr int g(){ return 1; } ";
    let pre = format!("{f}namespace legacy{{ struct E; int a=g(); int b=f(); }}");
    let post = format!("{f}namespace acme{{ struct E; int a=f(); int b=f(); }}");
    compare(&pre, Some(&post), Some(&changed(&["acme::a"])));
    // The twins: constant in both images, dynamic in both, and the way back.
    compare(&pre, None, None);
    compare(&post.replace("acme", "legacy"), None, None);
    compare(&post, Some(&pre), None);
}

/// Two instantiated variables change places. One starts in each image, so
/// neither has an order.
#[test]
fn a_swap_of_what_starts_is_a_finding() {
    let swap = |starting: &str| {
        format!(
            "int f(); constexpr int g(){{ return 1; }} \
             template<class T> struct X{{ static int m; }}; \
             template<class T> int X<T>::m=[]{{ if constexpr(sizeof(T)==sizeof({starting})) \
             return f(); else return 1; }}(); \
             namespace legacy{{ struct E; }} int u(){{ return X<int>::m+X<char>::m; }}"
        )
    };
    compare(
        &swap("int"),
        Some(&swap("char").replace("legacy", "acme")),
        Some(&changed(&["X<char>::m"])),
    );
    compare(&swap("int"), None, None);
}

/// The value of an initializer that asks whether it is evaluated as a
/// constant.
const ASKS: &str = "int r(); constexpr int f(int){ return __builtin_is_constant_evaluated()?30:55; } \
     constexpr int g(int i){ return i?r():f(0); } ";

/// A variable of a function that was constant gives another value at its first
/// call when it is not, so it is asked too. It is matched in its own function.
#[test]
fn a_variable_of_a_function_that_is_no_longer_constant_is_a_finding() {
    for storage in ["static", "static thread_local", "thread_local", "static const"] {
        let pre = format!(
            "{ASKS}namespace legacy{{ struct E; inline int o(){{ {storage} int v=g(0); return v; }} \
             inline int p(){{ {storage} int v=g(1); return v; }} }}"
        );
        let post = pre.replace("legacy", "acme").replace("v=g(0)", "v=g(1)");
        compare(&pre, Some(&post), Some(&changed(&["acme::o()::v"])));
        compare(&pre, None, None);
        // The way back, and one that only the post-image has.
        compare(&post, Some(&pre), None);
        let only_o = pre.split_once("inline int p").unwrap().0.to_owned() + "}";
        compare(&only_o, Some(&pre), None);
    }
    // The second of a name in one function, and one of a lambda.
    let two = |i: u8| {
        format!(
            "{ASKS}inline int o(){{ {{ static int v=g(1); }} {{ static int v=g({i}); return v; }} }}"
        )
    };
    compare(&two(0), Some(&two(1)), Some(&changed(&["o()::v"])));
    // Of three, each answers for itself.
    let three = format!(
        "{ASKS}namespace legacy{{ inline int o(){{ {{ static int v=g(0); }} \
         {{ static int v=g(1); }} {{ static int v=g(0); return v; }} }} }}"
    );
    compare(&three, None, None);
    let lambda = |i: u8| {
        format!(
            "{ASKS}template<class T> int t(){{ return []{{ static int v=g(sizeof(T)*{i}); return v; }}(); }} \
             int u(){{ return t<int>(); }}"
        )
    };
    compare(&lambda(0), Some(&lambda(0)), None);
    for standard in STANDARDS {
        let read = |i| read_with(&lambda(i), standard, true).unwrap();
        let Some(Why::NoLongerConstant(names)) = why(&read(0), &read(1)) else { panic!() };
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names[0].contains("::operator()()") && names[0].ends_with("::v"), "{names:?}");
    }
}

/// The destructor of a variable that was constant runs in both images. Its
/// value is still no longer constant.
#[test]
fn a_registered_destructor_does_not_hide_that_a_value_is_no_longer_constant() {
    let x = |i: u8| {
        format!(
            "{ASKS}struct R{{ int v; constexpr R(int i):v(i){{}} ~R(); }}; R a=g({i}); R b=g(1);"
        )
    };
    compare(&x(0), Some(&x(1)), Some(&changed(&["a"])));
    compare(&x(0), None, None);
}

/// A name of the moved namespace is the same variable, also as a template
/// argument. One that stays, and one that was in the
/// destination already, keep their own.
#[test]
fn a_moved_variable_answers_for_itself() {
    compare("int f(); namespace legacy{ struct E{}; int a=f(); }", None, None);
    compare(
        &format!(
            "{X}f(); namespace legacy{{ struct E{{}}; }} int u(){{ return X<legacy::E>::m; }}"
        ),
        None,
        None,
    );
    let g = "int f(); constexpr int g(){ return 1; } ";
    let pre =
        format!("{g}namespace acme{{ int a=f(); }} namespace legacy{{ int a=g(); int c=f(); }}");
    let post =
        format!("{g}namespace acme{{ int a=f(); int c=f(); }} namespace legacy{{ int a=f(); }}");
    compare(&pre, Some(&post), Some(&changed(&["legacy::a"])));
}

/// The table of `text`, its own list, and the declarations of its variables
/// by name, in the order of the source.
fn parts(text: &str, standard: &str) -> (Table, StartList, Vec<(String, DeclId)>) {
    let (_dir, observer) = observer(text, "m.cpp", standard);
    let rules = rules();
    let read = |unit: &slip_kiln::Unit<'_>| {
        with_input(unit, &<[u8]>::to_vec, |input| {
            let decls = &input.ast.decls;
            let variables = decls
                .ids()
                .filter(|&d| decls.var(d).is_some() || decls.get(d).kind().is_function());
            let names = variables.map(|d| (slip_digest::display_name(input.ast, d), d)).collect();
            (Table::of(input, &rules), names)
        })
        .unwrap()
    };
    let (_, out) = parse_observer_then(
        &observer,
        Phase::Map,
        0,
        options(true),
        read,
        |(table, names), list| (table, list.unwrap(), names),
    )
    .unwrap();
    out.unwrap()
}

/// Changes a list. A declaration is named as [`parts`] names it.
type Edit<'a> = &'a dyn Fn(&mut StartList, &dyn Fn(&str) -> DeclId);

/// `text` with the list that `edit` makes of its own.
fn supplied(
    text: &str,
    standard: &str,
    edit: impl FnOnce(&mut StartList, &dyn Fn(&str) -> DeclId),
) -> Result<StartUp, String> {
    let (table, mut list, names) = parts(text, standard);
    edit(&mut list, &|name| names.iter().find(|(n, _)| n == name).unwrap().1);
    Ok(stored(&table.join(&list)?))
}

fn entry(decl: DeclId, phase: StartPhase) -> StartEntry {
    StartEntry { decl, phase, if_used: false }
}

/// A list that does not fit the tree gives no answer, and never one with less
/// in it.
#[test]
fn a_list_that_does_not_fit_the_unit_has_no_answer() {
    const TEXT: &str = "int f(); template<class T> int v=f(); int a=f(); \
         int u(){ static int s=f(); return s; }";
    for standard in STANDARDS {
        let error = |edit: Edit<'_>| supplied(TEXT, standard, edit).unwrap_err();
        let unknown = "the start-up list names a declaration that is no variable of the unit";
        assert_eq!(error(&|l, id| l.order[0].decl = id("u()")), unknown);
        assert_eq!(error(&|l, id| l.variables[0].decl = id("u()")), unknown);
        assert_eq!(
            error(&|l, _| l.variables.push(l.variables[0])),
            "the start-up list has two rows for a"
        );
        assert_eq!(error(&|l, _| l.order.push(l.order[0])), "the start-up list starts a twice");
        assert_eq!(
            error(&|l, id| l.order.push(entry(id("v"), StartPhase::Ordered))),
            "the start-up list starts the variable of a template"
        );
        let local = error(&|l, _| {
            let of_u = l.variables.iter().find(|v| v.decl != l.order[0].decl).unwrap().decl;
            l.order.push(entry(of_u, StartPhase::Ordered));
        });
        assert!(local.ends_with("::s of a function"), "{local}");
        assert!(supplied(TEXT, standard, |_, _| {}).is_ok());
    }
}

/// A variable without a row runs, and one that has an entry starts whatever
/// its row says.
#[test]
fn what_the_list_leaves_out_or_starts_counts_as_a_start() {
    const TEXT: &str = "int a=1; int b=2;";
    for standard in STANDARDS {
        let ordinary = |edit: Edit<'_>| supplied(TEXT, standard, edit).unwrap().ordinary();
        assert_eq!(ordinary(&|_, _| {}), 0);
        assert_eq!(ordinary(&|l, id| l.variables.retain(|v| v.decl != id("a"))), 1);
        assert_eq!(ordinary(&|l, id| l.order.push(entry(id("a"), StartPhase::Ordered))), 1);
    }
}

/// A row and an entry may name any declaration of the variable.
#[test]
fn any_declaration_of_a_variable_names_it() {
    const TEXT: &str = "int f(); extern int a; int a=f();";
    for standard in STANDARDS {
        let own = supplied(TEXT, standard, |_, _| {}).unwrap();
        let first = supplied(TEXT, standard, |l, id| {
            assert_ne!(l.order[0].decl, id("a"));
            l.variables[0].decl = id("a");
            l.order[0].decl = id("a");
        });
        assert_eq!(first.unwrap(), own);
    }
    // Two definitions in the words of the standard, one variable.
    starts("struct S{ static constexpr int a=1; }; constexpr int S::a; int x=S::a;", &[], 0);
}

/// The order and the marks of the list are compared for what starts in both
/// images. A variable that only one of them starts moves no other.
#[test]
fn another_order_or_mark_of_the_same_variables_is_a_finding() {
    const PRE: &str = "int f(); namespace legacy{ int a=f(); int b=f(); int c=f(); }";
    let post = PRE.replace("legacy", "acme");
    let order =
        |names: &[&str]| Some(Why::OrderChanged(names.iter().map(|&n| n.to_owned()).collect()));
    for standard in STANDARDS {
        let pre = supplied(PRE, standard, |_, _| {}).unwrap();
        let after = |edit: Edit<'_>| why(&pre, &supplied(&post, standard, edit).unwrap());
        assert_eq!(after(&|_, _| {}), None);
        assert_eq!(after(&|l, _| l.order.swap(0, 1)), order(&["acme::a"]));
        assert_eq!(after(&|l, _| l.order.rotate_right(1)), order(&["acme::a", "acme::b"]));
        assert_eq!(
            after(&|l, _| l.order[0].phase = StartPhase::Prioritized(200)),
            order(&["acme::a"])
        );
        assert_eq!(after(&|l, _| l.order[1].if_used = true), order(&["acme::b"]));
        // Without `b`, which is constant then, the others keep their order.
        assert_eq!(
            after(&|l, id| {
                l.order.remove(1);
                let b = l.variables.iter_mut().find(|v| v.decl == id("acme::b")).unwrap();
                *b = VariableStart {
                    decl: b.decl,
                    init: StaticInit::Constant,
                    destruction: Some(StaticDestruction::Trivial),
                };
            }),
            None
        );
    }
    // The priorities themselves, and the order of real parses.
    for standard in STANDARDS {
        let at = |n| {
            supplied(PRE, standard, |l, _| l.order[0].phase = StartPhase::Prioritized(n)).unwrap()
        };
        let named = Some(Why::OrderChanged(vec!["legacy::a".to_owned()]));
        assert_eq!(why(&at(200), &at(201)), named);
        assert_eq!(why(&at(200), &at(200)), None);
    }
    compare(
        PRE,
        Some("int f(); namespace acme{ int b=f(); int a=f(); int c=f(); }"),
        order(&["acme::a"]).as_ref(),
    );
}

/// A finding that the accepted reasons name keeps its name.
#[test]
fn an_order_does_not_replace_an_earlier_reason() {
    let pre = format!("{X}f(); int u(){{ return X<int>::m; }} int a=f(); int b=f();");
    for standard in STANDARDS {
        let read = |swap: bool| {
            supplied(&pre, standard, |l, _| {
                if swap {
                    l.order.reverse();
                }
            })
            .unwrap()
        };
        assert_eq!(why(&read(false), &read(true)), Some(Why::OrderSensitive));
    }
}

/// What the front end refuses has no list, which is not an empty one. The
/// reader of the unit has run then, and its shard is there.
#[test]
fn a_unit_with_errors_or_in_c_has_no_list() {
    let list = |text: &str, file: &str, standard: &str| {
        let (_dir, mut observer) = observer(text, file, standard);
        if file == "m.c" {
            observer.command.argv[0] = b"clang".to_vec();
            observer.language = Language::C;
        }
        let read = |unit: &slip_kiln::Unit<'_>| unit.inputs().len();
        parse_observer_then(&observer, Phase::Map, 0, options(true), read, |n, l| (n, l)).unwrap()
    };
    for standard in STANDARDS {
        let (shard, out) = list("int f(); int a=f(); int b=nothing;", "m.cpp", standard);
        assert_ne!(shard.outcome.status, Status::Ok);
        assert_eq!(out, Some((1, Err(NoStartList::Errors))), "{standard}");
    }
    let (shard, out) = list("int a=1;", "m.c", "c17");
    assert_eq!(shard.outcome.status, Status::Ok, "{}", shard.outcome.message);
    assert_eq!(out, Some((1, Err(NoStartList::NotCxx))));
}

/// Asking for the list last changes nothing that was taken from the unit.
#[test]
fn the_list_changes_nothing_else_of_the_parse() {
    let text = format!("{X}f(); int u(){{ return X<int>::m; }} int a=f();");
    for standard in STANDARDS {
        let (_dir, observer) = observer(&text, "m.cpp", standard);
        let rules = RuleTable::empty();
        let digests = |unit: &slip_kiln::Unit<'_>| {
            let options = Options {
                rules: &rules,
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                owned_lists: false,
                tokens: &[],
            };
            digest_unit(unit, &options, &<[u8]>::to_vec).unwrap()
        };
        let (plain, one) =
            parse_observer_with(&observer, Phase::Map, 0, options(false), digests).unwrap();
        let (with, two) =
            parse_observer_then(&observer, Phase::Map, 0, options(false), digests, |d, l| {
                assert_eq!(l, Err(NoStartList::NotRecorded));
                d
            })
            .unwrap();
        assert_eq!(one, two, "{standard}");
        assert_eq!(plain.outcome.status, with.outcome.status);
        assert_eq!(plain.inputs, with.inputs);
    }
}
