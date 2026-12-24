//! WP-622. Programs in which a function or variable with C language linkage
//! has declarations in more than one place, migrated in each mode, the judged
//! control first. What a mode publishes gives the values of the sources with
//! Clang (no `-O`) and with GCC 13, else 14 (`-O2`); `wp622_programs/*.txt`
//! says which modes publish. Site ladders and ordinary mode are run where they
//! answer otherwise than the judged control, where they lost a right image, and
//! for the known wrong programs.
//!
//! What a mode did before this rule was measured once, with Clang 19 and GCC 14
//! at `-O0` and `-O2`. A right image gives the value of the sources with each
//! of them that builds the sources: GCC does not link those of `df-in-pick`,
//! `rd-inline` and `jo-inline`, so Clang alone judges these.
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
/// - `loss`: the modes that published a right image before this rule and why
///   they publish none now, a KNOWN COST and not wanted behaviour;
/// - `was_wrong`: the modes that published a wrong image before and none now;
/// - `never`: the modes that published no image before either;
/// - `wrong`: KNOWN WRONG (WP-675), what GCC's program of the image returns,
///   after `<modes>: ` where the other modes publish a right one;
/// - `#`: a comment;
/// - `stay`: a line of the policy.
///
/// Each mode is in one line of `publishes`, `fold_error`, `loss`, `was_wrong`
/// and `never`.
#[derive(Default)]
struct Case<'a> {
    name: &'a str,
    value: i32,
    gcc: Option<i32>,
    publishes: Vec<&'a str>,
    fold_error: Vec<&'a str>,
    losses: Vec<&'a str>,
    others: Vec<&'a str>,
    wrong: Option<Wrong<'a>>,
    policy: String,
    files: Vec<(&'a str, &'a str)>,
}

/// The modes that publish a wrong image (none named: each that publishes), and
/// what GCC's program of it returns, if it builds.
struct Wrong<'a>(&'a str, Option<i32>);

impl Wrong<'_> {
    fn covers(&self, mode: &str) -> bool {
        self.0.is_empty() || self.0.split(' ').any(|m| m == mode)
    }
}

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
            "loss" => {
                case.losses.extend(rest.split_once(": ").expect("the cause").0.split(' '));
            }
            "was_wrong" | "never" => case.others.extend(rest.split(' ')),
            "wrong" => {
                let (modes, code) = rest.split_once(": ").unwrap_or(("", rest));
                case.wrong = Some(Wrong(modes, value(code)));
            }
            "#" => {}
            "stay" => case.policy.extend([line, "\n"]),
            _ => panic!("{}: {line}", case.name),
        }
    }
    let mut told = [&case.publishes[..], &case.fold_error, &case.losses, &case.others].concat();
    told.sort_unstable();
    assert_eq!(told, ["judged", "ladders", "ordinary"], "{}: one line for each mode", case.name);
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
            let as_judged = answer(mode) == answer("judged") && !case.losses.contains(&mode);
            if mode != "judged" && as_judged && case.wrong.is_none() {
                continue;
            }
            let error = case.fold_error.contains(&mode);
            let options = (options, i32::from(error));
            let run = migrate_expecting(&[STANDARD], &tag, main, &others, &case.policy, options);
            assert_eq!(run.stop() == "fold_error", error, "{tag}: {:?}", run.summary);
            assert_eq!(run.code, case.value, "{tag}: {:?}", run.summary);
            let published = !run.patch.is_empty();
            assert_eq!(published, case.publishes.contains(&mode), "{tag}: {:?}", run.summary);
            if judged.contains(&run.patch) {
                continue;
            }
            if let Some(codes) = gcc_or_none(&run, &tag, STANDARD, &units) {
                let after = if published {
                    case.wrong.as_ref().filter(|w| w.covers(mode)).map_or(case.gcc, |w| w.1)
                } else {
                    case.gcc
                };
                assert_eq!(codes, [case.gcc, after], "{tag}: {}", run.patch);
            }
            judged.push(run.patch);
        }
    }
}

const DEPENDENCY: &str = include_str!("wp622_programs/dependency.txt");
const DECLARED_FORMS: &str = include_str!("wp622_programs/declared-forms.txt");
const OWNED: &str = include_str!("wp622_programs/owned.txt");
const DESTINATION: &str = include_str!("wp622_programs/destination.txt");
const DEFAULTS: &str = include_str!("wp622_programs/defaults.txt");
const DEFAULT_USE: &str = include_str!("wp622_programs/default-use.txt");
const BLOCK_SCOPE: &str = include_str!("wp622_programs/block-scope.txt");
const FOUND: &str = include_str!("wp622_programs/found.txt");
const OTHER: &str = include_str!("wp622_programs/other.txt");
const MOVED_USE: &str = include_str!("wp622_programs/moved-use.txt");

/// The right images this rule costs, for each mode. A program that is lost or
/// comes back changes a number here and in `docs/wp/WP-622.md`.
#[test]
fn wp622_programs_losses() {
    let texts = [
        DEPENDENCY,
        DECLARED_FORMS,
        OWNED,
        DESTINATION,
        DEFAULTS,
        DEFAULT_USE,
        BLOCK_SCOPE,
        FOUND,
        OTHER,
    ];
    let cases: Vec<_> =
        texts.iter().flat_map(|text| text.split("=== ").skip(1)).map(parse).collect();
    assert_eq!(cases.len(), 192);
    let count = |mode| cases.iter().filter(|case| case.losses.contains(&mode)).count();
    assert_eq!(["judged", "ladders", "ordinary"].map(count), [9, 16, 7]);
    // Written for one condition of the rule, so counted apart.
    let cases: Vec<_> = MOVED_USE.split("=== ").skip(1).map(parse).collect();
    assert_eq!(cases.len(), 22);
    let count = |mode| cases.iter().filter(|case| case.losses.contains(&mode)).count();
    assert_eq!(["judged", "ladders", "ordinary"].map(count), [17, 11, 0]);
}

/// A read-only header declares the entity in the root, and holds macros that
/// name it or uses of its own.
#[test]
fn wp622_programs_dependency() {
    check(DEPENDENCY);
}

/// The forms of a read-only declaration and of the owned definition:
/// functions and variables.
#[test]
fn wp622_programs_declared_forms() {
    check(DECLARED_FORMS);
}

/// Every declaration is owned, and something parts them: a macro, a policy, a
/// use.
#[test]
fn wp622_programs_owned() {
    check(OWNED);
}

/// The destination already declares the entity, in a dependency (`rd`) or in
/// owned code (`jo`).
#[test]
fn wp622_programs_destination() {
    check(DESTINATION);
}

/// Two namespaces declare the function, with default arguments of their own.
#[test]
fn wp622_programs_defaults() {
    check(DEFAULTS);
}

/// A call that moves could take the default argument of another declaration.
#[test]
fn wp622_programs_default_use() {
    check(DEFAULT_USE);
}

/// The read-only declaration is at block scope.
#[test]
fn wp622_programs_block_scope() {
    check(BLOCK_SCOPE);
}

/// A use that finds another declaration after the move. GCC takes the
/// constant value, the definition and the address from it: KNOWN WRONG, owned
/// by WP-675.
#[test]
fn wp622_known_wrong_programs_found() {
    check(FOUND);
}

/// Other packages' programs of the same kind.
#[test]
fn wp622_programs_other() {
    check(OTHER);
}

/// A read-only header declares the entity in the root, and a template that
/// moves uses it: with a declaration outside the root too, the definition does
/// not stay behind for the use to find that one.
#[test]
fn wp622_programs_moved_use() {
    check(MOVED_USE);
}
