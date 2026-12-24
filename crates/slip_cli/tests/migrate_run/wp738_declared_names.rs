//! WP-738. The unqualified name in a declaration is the name of that
//! declaration, not a reference to another declaration of the same entity: a
//! function or variable with C language linkage that a namespace declares, and
//! a file declares again at file scope, keeps its text there
//! (`spec/migrate.md` §11.3). Each program has a second file whose function
//! moves; a run that ends for the first file's sake publishes nothing.
use super::wp571_split::{LADDERS, migrate_expecting};
use super::wp622_c_linkage::gcc;

const STANDARDS: [&str; 3] = ["-std=c++17", "-std=c++20", "-std=c++23"];
const JUDGED: &[&str] = &["--judged-control"];

/// `=== name`, then how the run ends with what the program returns, and the
/// lines the patch adds, in its order, each with its `+` (none: no patch);
/// then `--- file` and its text.
struct Case<'a> {
    name: &'a str,
    stop: &'a str,
    value: i32,
    added: Vec<&'a str>,
    files: Vec<(&'a str, &'a str)>,
}

fn cases(text: &str) -> impl Iterator<Item = Case<'_>> {
    text.split("=== ").skip(1).map(|case| {
        let mut parts = case.split("--- ");
        let mut head = parts.next().unwrap().lines();
        let name = head.next().unwrap();
        let (stop, value) = head.next().unwrap().split_once(' ').unwrap();
        let value = value.parse().unwrap();
        let files = parts.map(|part| part.split_once('\n').unwrap()).collect();
        Case { name, stop, value, added: head.collect(), files }
    })
}

/// The run ends as `case` says and publishes its image, which gives the values
/// of its sources with Clang, and with GCC too.
fn check(case: &Case<'_>, mode: &str, options: &[&str], standard: &str) {
    let tag = format!("wp738-{}-{mode}-{}", case.name, &standard[5..]);
    let main = case.files.iter().find(|f| f.0 == "m.cpp").unwrap().1;
    let others: Vec<_> = case.files.iter().copied().filter(|f| f.0 != "m.cpp").collect();
    let unit = |f: &&str| std::path::Path::new(f).extension().is_some_and(|e| e == "cpp");
    let units: Vec<_> = case.files.iter().map(|f| f.0).filter(unit).collect();
    let exit = i32::from(case.stop == "fold_error");
    let run = migrate_expecting(&[standard], &tag, main, &others, "", (options, exit));
    assert_eq!(run.stop(), case.stop, "{tag}: {:?}", run.summary);
    let lines = run.patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++ "));
    assert_eq!(lines.collect::<Vec<_>>(), case.added, "{tag}");
    assert_eq!(run.code, case.value, "{tag}");
    if let Some(codes) = gcc(&run, &tag, standard, &units) {
        assert_eq!(codes, [case.value; 2], "{tag}: {}", run.patch);
    }
}

fn judged(text: &str) {
    for case in cases(text) {
        for standard in STANDARDS {
            check(&case, "judged", JUDGED, standard);
        }
    }
}

const DEPENDENCY: &str = include_str!("wp738_programs/dependency.txt");

/// A read-only header declares the entity, which stays; owned files declare or
/// define it again, one of them in a namespace that would move.
#[test]
fn wp738_an_entity_of_a_dependency_is_declared_again() {
    judged(DEPENDENCY);
}

/// An owned header declares the entity again, so every reader of it fails when
/// that name is edited, and the ladders have no reader left to publish for.
#[test]
fn wp738_the_ladders_publish_beside_an_owned_header() {
    let case = cases(DEPENDENCY).find(|c| c.name == "dep-owned-header").unwrap();
    check(&case, "ladders", LADDERS, "-std=c++20");
}

/// Owned code declares the entity in the old namespace. Its definition there
/// moves, and the declaration at file scope still names the same entity.
#[test]
fn wp738_an_owned_entity_is_declared_again() {
    judged(include_str!("wp738_programs/owned.txt"));
}

/// Something else in the file moves. Kiln then answers whether the declared
/// name can stay as written, and does not for these.
#[test]
fn wp738_the_file_has_a_mover() {
    judged(include_str!("wp738_programs/movers.txt"));
}

/// The bytes of the declared name are read again as something else: a call
/// through another macro, or a function of its own in another file.
#[test]
fn wp738_the_declared_name_is_shared_text() {
    judged(include_str!("wp738_programs/shared-text.txt"));
}

/// The other names of such a declaration are references and follow what they
/// name; so does a declarator-id with a qualifier.
#[test]
fn wp738_a_reference_in_the_declaration_is_spelled() {
    judged(include_str!("wp738_programs/references.txt"));
}

/// A class befriends a function or class that stays with its header. A run that
/// moves the class has to give the name its path (`friend int legacy::g(int)`),
/// because the bare name befriends one of the new namespace. That declaration
/// is in the namespace P0 spells toward, so the rule leaves it alone
/// (`rq_declared_name_of_its_own_namespace_is_spelled`).
#[test]
fn wp738_a_friend_of_a_dependency_in_its_own_namespace() {
    judged(include_str!("wp738_programs/friends.txt"));
}
