//! WP-622. Programs in which a function or variable with C language linkage
//! has declarations in more than one place, migrated in each mode, the judged
//! control first. What a mode publishes gives the values of the sources with
//! Clang and with GCC; `wp622_programs/*.txt` says which modes publish. Site
//! ladders and ordinary mode are run where they answer otherwise than the
//! judged control, and for the known wrong programs.
use super::wp571_split::migrate_expecting;
use super::wp622_c_linkage::{MODES, gcc_or_none};

/// The programs were run by hand as C++17, where they are valid, and as C++20
/// too: the same results, but for `own-held-def`, whose image the ladders
/// publish there (on both sides of this rule).
const STANDARD: &str = "-std=c++23";

/// `=== name`, then a line for each of these, then `--- file` and its text:
/// - `value`: what Clang's program returns, and with `gcc` what GCC's does
///   where that is another value (`none`: it does not build);
/// - `publishes`: the modes that publish an image;
/// - `fold_error`: the modes whose run ends with that error, on both sides of
///   this rule;
/// - `loss`: a mode that published a right image before this rule and why it
///   does not now, a KNOWN COST and not wanted behaviour;
/// - `wrong`: KNOWN WRONG (WP-675), what GCC's program of the image returns;
/// - `stay`: a line of the policy.
#[derive(Default)]
struct Case<'a> {
    name: &'a str,
    value: i32,
    gcc: Option<i32>,
    publishes: Vec<&'a str>,
    fold_error: Vec<&'a str>,
    losses: Vec<&'a str>,
    wrong: Option<Wrong>,
    policy: String,
    files: Vec<(&'a str, &'a str)>,
}

/// What GCC's program of a wrong image returns, if it builds.
struct Wrong(Option<i32>);

fn parse(text: &str) -> Case<'_> {
    let mut parts = text.split("--- ");
    let mut head = parts.next().unwrap().lines();
    let mut case = Case { name: head.next().unwrap(), ..Case::default() };
    let value = |v: &str| (v != "none").then(|| v.parse().unwrap());
    for line in head {
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        match key {
            "value" => {
                case.value = rest.parse().unwrap();
                case.gcc = Some(case.value);
            }
            "gcc" => case.gcc = value(rest),
            "publishes" => case.publishes = rest.split(' ').filter(|m| !m.is_empty()).collect(),
            "fold_error" => case.fold_error = rest.split(' ').collect(),
            "loss" => case.losses.push(rest.split_once(": ").expect("the cause").0),
            "wrong" => case.wrong = Some(Wrong(value(rest))),
            "stay" => case.policy.extend([line, "\n"]),
            _ => panic!("{}: {line}", case.name),
        }
    }
    case.files = parts.map(|part| part.split_once('\n').unwrap()).collect();
    case
}

fn check(text: &str) {
    for case in text.split("=== ").skip(1).map(parse) {
        let main = case.files.iter().find(|f| f.0 == "m.cpp").unwrap().1;
        let others: Vec<_> = case.files.iter().copied().filter(|f| f.0 != "m.cpp").collect();
        let units: Vec<_> = case
            .files
            .iter()
            .map(|f| f.0)
            .filter(|name| name.strip_suffix(".cpp").is_some())
            .collect();
        // Images GCC has judged: two modes often publish the same one.
        let mut judged = Vec::new();
        for (mode, options) in MODES {
            let tag = format!("wp622-programs-{}-{mode}", case.name);
            let answer = |mode| (case.publishes.contains(&mode), case.fold_error.contains(&mode));
            if mode != "judged" && answer(mode) == answer("judged") && case.wrong.is_none() {
                continue;
            }
            let error = case.fold_error.contains(&mode);
            let options = (options, i32::from(error));
            let run = migrate_expecting(&[STANDARD], &tag, main, &others, &case.policy, options);
            assert_eq!(run.stop() == "fold_error", error, "{tag}: {:?}", run.summary);
            assert_eq!(run.code, case.value, "{tag}: {:?}", run.summary);
            let published = !run.patch.is_empty();
            assert_eq!(published, case.publishes.contains(&mode), "{tag}: {:?}", run.summary);
            assert!(!published || !case.losses.contains(&mode), "{tag}: no loss any more");
            if judged.contains(&run.patch) {
                continue;
            }
            if let Some(codes) = gcc_or_none(&run, &tag, STANDARD, &units) {
                let after = if published {
                    case.wrong.as_ref().map_or(case.gcc, |w| w.0)
                } else {
                    case.gcc
                };
                assert_eq!(codes, [case.gcc, after], "{tag}: {}", run.patch);
            }
            judged.push(run.patch);
        }
    }
}

/// A read-only header declares the entity in the root, and holds macros that
/// name it or uses of its own.
#[test]
fn wp622_programs_dependency() {
    check(include_str!("wp622_programs/dependency.txt"));
}

/// The forms of a read-only declaration and of the owned definition:
/// functions and variables.
#[test]
fn wp622_programs_declared_forms() {
    check(include_str!("wp622_programs/declared-forms.txt"));
}

/// Every declaration is owned, and something parts them: a macro, a policy, a
/// use.
#[test]
fn wp622_programs_owned() {
    check(include_str!("wp622_programs/owned.txt"));
}

/// The destination already declares the entity, in a dependency (`rd`) or in
/// owned code (`jo`).
#[test]
fn wp622_programs_destination() {
    check(include_str!("wp622_programs/destination.txt"));
}

/// Two namespaces declare the function, with default arguments of their own.
#[test]
fn wp622_programs_defaults() {
    check(include_str!("wp622_programs/defaults.txt"));
}

/// A call that moves could take the default argument of another declaration.
#[test]
fn wp622_programs_default_use() {
    check(include_str!("wp622_programs/default-use.txt"));
}

/// The read-only declaration is at block scope.
#[test]
fn wp622_programs_block_scope() {
    check(include_str!("wp622_programs/block-scope.txt"));
}

/// A use that finds another declaration after the move. GCC takes the
/// constant value, the definition and the address from it: KNOWN WRONG, owned
/// by WP-675.
#[test]
fn wp622_known_wrong_programs_found() {
    check(include_str!("wp622_programs/found.txt"));
}

/// Other packages' programs of the same kind.
#[test]
fn wp622_programs_other() {
    check(include_str!("wp622_programs/other.txt"));
}
