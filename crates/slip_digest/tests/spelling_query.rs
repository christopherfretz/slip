//! `slip_digest::spelling::check_and_ask` (WP-985,
//! `spec/landed/migrate/WP-985.md`): what is asked at a refuted name, and which
//! declaration is wanted there. Each program marks its obligations with `«` and
//! `»`. The keys are those of the entities that the program declares, so what a
//! name denotes and what is wanted there are two of them.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use slip_digest::map::with_input;
use slip_digest::query::Keys;
use slip_digest::spelling::{
    Obligation, Refuted, Requirement, Spelling, WalkInputs, check_and_ask,
    check_spellings_and_heads_with_requirements,
};
use slip_digest::{Input, ReadOnly};
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::spelling_answers::{Answer, Candidate, Decided, NotAsked, SpellingList, Word as _};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

/// A program without its marks, and the bytes of each.
fn unmark(text: &str) -> (String, Vec<(u32, u32)>) {
    let (mut out, mut marks, mut open) = (String::new(), Vec::new(), None);
    for c in text.chars() {
        match c {
            '«' => open = Some(out.len() as u32),
            '»' => marks.push((open.take().expect("a » without «"), out.len() as u32)),
            _ => out.push(c),
        }
    }
    assert!(open.is_none(), "a « without »");
    (out, marks)
}

/// The key of the one entity that the host calls `name`.
fn key_of(unit: &Unit<'_>, input: &Input<'_>, name: &str) -> Digest {
    let (mut keys, ast) = (Keys::new(input), input.ast);
    let of = ast.decls.ids().filter(|&d| slip_kiln::written::origin(unit, d) == d);
    let mut of: Vec<_> = of.map(|d| keys.entity(d)).collect();
    of.retain(|&e| slip_digest::display_name(ast, e) == name);
    of.sort();
    of.dedup();
    let mut of: Vec<_> = of.into_iter().map(|e| keys.key_id(e).unwrap()).collect();
    of.dedup();
    assert_eq!(of.len(), 1, "{name}");
    of[0]
}

struct Asked {
    errors: u32,
    said: Vec<Spelling>,
    refuted: Vec<Refuted>,
}

/// Asks at each mark of `text` for the entity `wants` names there, in a parse
/// with what `options` records. The run moves `legacy` to `acme`.
fn ask_with(
    text: &str,
    wants: &[&str],
    requirements: &[Option<Requirement>],
    options: ParseOptions<'_>,
) -> Asked {
    let dir = case_scratch::Scratch::in_test_root_or_temp("slip-digest-spelling-query")
        .unwrap()
        .canonicalized()
        .unwrap();
    let (text, marks) = unmark(text);
    std::fs::write(dir.join("m.cpp"), &text).unwrap();
    std::fs::write(dir.join("front.inc"), "lib::\n").unwrap();
    let words = ["clang++", "-std=c++20", "-c", "m.cpp"];
    let observer = Observer {
        id: Digest([5; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: words.iter().map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let file = dir.join("m.cpp").to_str().unwrap().as_bytes().to_vec();
    let rules = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"legacy".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"acme".to_vec()),
    }])
    .unwrap();
    let walk = WalkInputs {
        rules: &rules,
        read_only: ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
    };
    let (_, asked) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        with_input(unit, &<[u8]>::to_vec, |input| {
            assert_eq!(marks.len(), wants.len());
            let obligations: Vec<_> = marks
                .iter()
                .zip(wants)
                .map(|(&(lo, hi), name)| Obligation {
                    file: file.clone(),
                    lo,
                    hi,
                    key: key_of(unit, input, name),
                })
                .collect();
            let (said, heads, refuted) =
                check_and_ask(unit, input, &walk, &obligations, &[], requirements, true);
            assert!(heads.is_empty());
            if unit.errors() == 0 {
                let (plain, _) = check_spellings_and_heads_with_requirements(
                    unit,
                    input,
                    &walk,
                    &obligations,
                    &[],
                    requirements,
                );
                assert_eq!(said, plain, "the check says the same without the questions");
            }
            Asked { errors: unit.errors(), said, refuted }
        })
        .unwrap()
    })
    .unwrap();
    asked.unwrap()
}

fn recording() -> ParseOptions<'static> {
    let mut options = ParseOptions::default();
    options.written_refs = true;
    options.pp_record = true;
    options.decl_extents_only = true;
    options.spelling_query = true;
    options
}

/// The answer at the one mark of a program, whose name is refuted.
fn ask(text: &str, wanted: &str) -> Answer {
    let asked = ask_with(text, &[wanted], &[], recording());
    assert_eq!(asked.errors, 0, "{text}");
    let [Refuted { at: 0, answer, .. }] = &asked.refuted[..] else {
        panic!("{text}: {:?} {:?}", asked.said, asked.refuted)
    };
    answer.clone()
}

fn listed(answer: Answer) -> SpellingList {
    let Answer::Listed(list) = answer else { panic!("{answer:?}") };
    list
}

/// The candidates that bind, as a reader would write them before the name.
fn binding(list: &SpellingList) -> Vec<String> {
    let text = |c: &Candidate| {
        let root = if c.text.rooted { "::" } else { "" };
        let path: String =
            c.text.components.iter().flat_map(|part| [part.as_str(), "::"]).collect();
        format!("{root}{path}")
    };
    list.candidates.iter().filter(|c| c.decided == Decided::Binds).map(text).collect()
}

fn refused(answer: &Answer) -> &'static str {
    let Answer::Refused(refusal) = answer else { panic!("{answer:?}") };
    refusal.word.word()
}

/// Of the overloads and the redeclarations of the name, the wanted one is that of
/// the key: every other one is in front of it.
#[test]
fn wp985_the_wanted_declaration_is_the_one_with_the_key() {
    let list = listed(ask(
        "int f(long); int f(int); int f(int); int f(int) { return 1; }
namespace a { int f(int); int g() { return «f»(1); } }\n",
        "f(int)",
    ));
    assert_eq!(binding(&list), ["::"]);
    assert_eq!((list.site.role.word(), list.site.class.word()), ("Expr", "Call"));
}

/// The declaration that a using-declaration brings is its own, not the shadow.
#[test]
fn wp985_a_declaration_is_wanted_through_a_using_declaration() {
    let list = listed(ask(
        "namespace lib { int f(int); } using lib::f;
namespace a { int f(int); int g() { return «f»(1); } }\n",
        "lib::f(int)",
    ));
    assert_eq!(binding(&list), ["lib::", "::lib::"]);
}

/// The wanted declaration is the template, though the name is of a
/// specialization, explicit or not.
#[test]
fn wp985_a_specialization_is_wanted_as_its_template() {
    for used in ["int", "char"] {
        let text = format!(
            "template<class T> struct V {{}}; template<> struct V<int> {{}};
namespace a {{ template<class T> struct V {{}}; «V»<{used}> v; }}\n"
        );
        assert_eq!(binding(&listed(ask(&text, "V"))), ["::"], "{used}");
    }
}

/// An entity of an unnamed namespace has a key, and the front end says how it can
/// be reached: through the directive that the namespace implies.
#[test]
fn wp985_an_entity_of_an_unnamed_namespace_is_asked_for() {
    let list = listed(ask(
        "namespace { int f(int) { return 1; } }
namespace a { int f(int); int g() { return «f»(1); } }\n",
        "(anonymous namespace)::f(int)",
    ));
    assert_eq!(binding(&list), ["::"]);
    assert_eq!(list.candidates[0].via.word(), "UsingDirective");
}

/// A member of a class. The judge of a migration obliges the name in front of
/// it, so no whole run asks this.
#[test]
fn wp985_a_member_of_a_class_has_a_word() {
    let text = "struct T { static int f(); };
struct S { static int f(); int g() { return «f»(); } };\n";
    assert_eq!(refused(&ask(text, "T::f()")), "Later/ClassMember");
    // Behind a qualifier, the question is one for the name in front.
    let text = "struct S { static int f(); }; struct T { static int f(); };
int g() { return S::«f»(); }\n";
    assert_eq!(refused(&ask(text, "T::f()")), "NotLeader");
    let text = "struct S { int f; }; struct T { int f; };
int g(S s) { return s.«f»; }\n";
    assert_eq!(refused(&ask(text, "T::f")), "MemberAccess");
}

#[test]
fn wp985_a_name_in_a_macro_argument_is_flagged_and_one_of_its_body_has_a_word() {
    let program = |define: &str, call: &str| {
        format!(
            "#define {define}\nint f(int);
namespace a {{ int f(int); int g() {{ return {call}; }} }}\n"
        )
    };
    let list = listed(ask(&program("ID(x) x", "ID(«f»(1))"), "f(int)"));
    assert!(list.site.in_macro_argument);
    assert_eq!(binding(&list), ["::"]);
    assert_eq!(refused(&ask(&program("CALL(x) «f»(x)", "CALL(1)"), "f(int)")), "MacroBody");
}

/// What is wanted has another name than the one that is written.
#[test]
fn wp985_no_declaration_of_the_name_has_the_key() {
    let answer = ask("int h(int); int f(int); int g() { return «f»(1); }\n", "h(int)");
    assert_eq!(answer, Answer::NotAsked(NotAsked::NoDeclaration));
}

/// The key of the run is that of the new name, so what is left at the old name and
/// what is at the new one have the same.
#[test]
fn wp985_two_declarations_with_the_key_are_not_asked() {
    let text = "namespace legacy { int f(int); } namespace acme { int f(int); }
namespace b { int f(int); int g() { return «f»(1); } }\n";
    let answer = ask(text, "acme::f(int)");
    assert_eq!(answer, Answer::NotAsked(NotAsked::SeveralDeclarations));
    // The walk that finds two entities with one key does not run on this one.
    let text = format!("{text}int error = nothing;\n");
    let asked = ask_with(&text, &["acme::f(int)"], &[], recording());
    assert_eq!(asked.errors, 1);
    let answers: Vec<_> = asked.refuted.iter().map(|of| &of.answer).collect();
    assert_eq!(answers, [&Answer::NotAsked(NotAsked::SeveralDeclarations)]);
}

/// The key of a definition's candidates is of all of them, and of no declaration.
#[test]
fn wp985_the_key_of_a_set_is_not_asked() {
    let text = "int pick(int); namespace a { template<class T> int pick(T); int pick(int); }
template<class T> int call(T t) { return «a::pick»(t); }\n";
    let needs = [Some(Requirement::DefinitionCandidates)];
    let asked = ask_with(text, &["pick(int)"], &needs, recording());
    let answers: Vec<_> = asked.refuted.iter().map(|of| &of.answer).collect();
    assert_eq!(answers, [&Answer::NotAsked(NotAsked::SetKey)], "{:?}", asked.said);
}

/// A unit that was not recorded for the query, and a name that holds.
#[test]
fn wp985_a_refusal_of_the_unit_is_the_answer_of_each_name() {
    let text = "int f(int); int h(int);
namespace a { int f(int); int g() { return «f»(1) + «f»(2) + «h»(3); } }\n";
    let mut options = recording();
    options.spelling_query = false;
    let asked = ask_with(text, &["f(int)", "f(int)", "h(int)"], &[], options);
    let of: Vec<_> = asked.refuted.iter().map(|of| (of.at, refused(&of.answer))).collect();
    assert_eq!(of, [(0, "UnitNotUsable"), (1, "UnitNotUsable")]);
    assert_eq!(asked.said[2], Spelling::Holds);
    assert_eq!(asked.refuted[0].found_name, "a::f(int)");
}

/// The call has no viable function, and the front end records what it found.
#[test]
fn wp985_a_unit_with_errors_is_asked() {
    let text = "int f(int);
namespace a { int f(const char *); int g() { return «f»(1); } }\n";
    let asked = ask_with(text, &["f(int)"], &[], recording());
    assert_eq!(asked.errors, 1);
    let [of] = &asked.refuted[..] else { panic!("{:?}", asked.said) };
    let list = listed(of.answer.clone());
    assert!(list.site.unit_has_errors);
    assert_eq!(binding(&list), ["::"]);
}

/// WP-987, `spec/model.md` §8.17: a list has the bytes that its texts replace, from
/// the start of the whole written name to the start of its last component. They are
/// the front end's: what is between the components is not read.
#[test]
fn wp987_a_list_has_the_range_in_front_of_the_name() {
    const HEAD: &str = "namespace lib { int f(int); } int f(int);
namespace a { namespace lib { int f(int); } int f(int); }
#define SAME(x) x
";
    for (before, inside, wanted) in [
        ("", "«f»(1)", "f(int)"),
        ("lib::", "lib::«f»(1)", "lib::f(int)"),
        ("a::lib::", "a::lib::«f»(1)", "lib::f(int)"),
        ("::a::lib :: ", "::a::lib :: «f»(1)", "lib::f(int)"),
        ("a /* :: */ :: ", "a /* :: */ :: «f»(1)", "f(int)"),
        ("lib::", "SAME(lib::«f»(1))", "lib::f(int)"),
        ("", "SAME(«f»)(1)", "f(int)"),
    ] {
        let text = format!("{HEAD}namespace a {{ int g() {{ return {inside}; }} }}\n");
        let list = listed_at_the_last(&text, wanted);
        let (lo, hi) = list.written.unwrap_or_else(|| panic!("{inside}: {list:?}"));
        let (text, _) = unmark(&text);
        assert_eq!(&text[lo as usize..hi as usize], before, "{inside}");
        assert!(text[hi as usize..].starts_with('f'), "{inside}");
        assert_eq!(list.site.written_components > 0, lo < hi, "{inside}");
    }
}

/// The qualifier is the text of an included file, and the name is not. No bytes of the
/// file of the name are what a text would replace.
#[test]
fn wp987_a_qualifier_of_another_file_has_no_range() {
    let text = "namespace lib { int f(int); }
namespace a { namespace lib { int f(int); } int g() { return
#include \"front.inc\"
«f»(1); } }\n";
    let list = listed_at_the_last(text, "lib::f(int)");
    assert_eq!((list.site.written_components, list.written), (1, None));
}

/// The list of the one name of `text`, which may have an error.
fn listed_at_the_last(text: &str, wanted: &str) -> SpellingList {
    let asked = ask_with(text, &[wanted], &[], recording());
    let [of] = &asked.refuted[..] else { panic!("{text}: {:?}", asked.said) };
    listed(of.answer.clone())
}

/// F2 of WP-987. The qualifier is an argument, and what it qualifies is of the
/// macro's body. The row of the argument's name answers, and the front end is asked
/// at it. It gives the texts of a name at its last component, so it refuses this one.
#[test]
fn wp987_a_qualifier_in_a_macro_argument_is_asked() {
    let text = "namespace lib { int f(); } namespace a { namespace lib { int f(); } }
#define CALL(n) n::f()
namespace a { int g() { return CALL(«lib»); } }\n";
    assert_eq!(refused(&ask(text, "lib")), "NotLeader");
}

/// F3 of WP-987. The text of neither name is the identifier that the front end has.
#[test]
fn wp987_an_operator_and_a_universal_character_name_are_asked() {
    let text = "struct T {}; int operator+(T, long);
namespace a { int operator+(T, int); int g(T t) { return «operator+»(t, 1); } }\n";
    let list = listed_at_the_last(text, "operator+(T, long)");
    assert_eq!(binding(&list), ["::"]);
    let text = "int \\u00e9t(int);
namespace a { int \\u00e9t(int); int g() { return «\\u00e9t»(1); } }\n";
    let list = listed_at_the_last(text, "\u{e9}t(int)");
    assert_eq!(binding(&list), ["::"]);
}

/// F4 of WP-987. The front end's tables have one declaration of the name with the
/// key. The other one is of a block, which only the walk finds. It does not run on a
/// unit with errors: there the one that the tables have is asked for.
#[test]
fn wp987_a_key_that_the_walk_finds_twice_is_not_asked() {
    let text = "namespace legacy { int h() { extern int f(int); return f(1); } }
namespace acme { int f(int); }
namespace b { int f(int); int g() { return «f»(1); } }\n";
    let asked =
        ask_with(&format!("{text}int error = nothing;\n"), &["acme::f(int)"], &[], recording());
    let [of] = &asked.refuted[..] else { panic!("{:?}", asked.said) };
    assert_eq!(binding(&listed(of.answer.clone())), ["acme::", "::acme::"]);
    let answer = ask(text, "acme::f(int)");
    assert_eq!(answer, Answer::NotAsked(NotAsked::SeveralDeclarations));
}
