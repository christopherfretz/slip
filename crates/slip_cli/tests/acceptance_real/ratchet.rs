//! What an end is worth against its row (`spec/landed/harness/WP-1124.md` §3), and the checks of
//! that rule.

use crate::table::{self, Expected};

/// How a run ended.
#[derive(Clone, Debug)]
pub enum End {
    Published,
    Nothing,
    List {
        item: String,
        step: Option<String>,
    },
    /// Neither a patch nor a list.
    Other(String),
}

impl std::fmt::Display for End {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Published => write!(f, "published"),
            Self::Nothing => write!(f, "nothing to publish"),
            Self::List { item, step } => {
                write!(f, "list: {item}, step:{}", step.as_deref().unwrap_or("none"))
            }
            Self::Other(said) => write!(f, "{said}"),
        }
    }
}

/// An end that is not that of the row is an error, a better one too.
pub fn judge(expected: &Expected, end: &End) -> Result<(), String> {
    match (expected, end) {
        (Expected::Published, End::Published) | (Expected::Nothing, End::Nothing) => Ok(()),
        (Expected::List { item, step }, End::List { item: now, step: next })
            if item == now && step == next =>
        {
            Ok(())
        }
        (Expected::Nothing | Expected::List { .. }, End::Published) => {
            Err("better than expected: set the row to published".to_owned())
        }
        (Expected::Published, end) => Err(format!("published before, and now: {end}")),
        (Expected::Nothing, end) => Err(format!("expected nothing to publish, and now: {end}")),
        (Expected::List { item, step }, end) => {
            let step = step.as_deref().unwrap_or("none");
            Err(format!("expected the list: {item}, step:{step}; and now: {end}"))
        }
    }
}

type Check = fn() -> Result<(), String>;

pub const CHECKS: [(&str, Check); 3] = [
    ("only_the_end_of_the_row_passes", only_the_end_of_the_row_passes),
    ("a_directory_without_a_row_fails_and_a_row_without_one", a_row_and_a_directory_go_together),
    ("a_row_says_all_it_has_to", a_row_says_all_it_has_to),
];

fn only_the_end_of_the_row_passes() -> Result<(), String> {
    let text = |text: &str| text.to_owned();
    let list = |item: &str, step: Option<&str>| (text(item), step.map(text));
    let of = |(item, step)| Expected::List { item, step };
    let end = |(item, step)| End::List { item, step };
    let a = || list("gap spelling (sema_no_member)", Some("stay"));
    let b = || list("gap proof (digest_different)", Some("stay"));
    let c = || list("gap spelling (sema_no_member)", None);
    let broken = || End::Other(text("exit status Some(3)"));
    let better = "better than expected: set the row to published";
    for (expected, end, said) in [
        (Expected::Published, End::Published, None),
        (Expected::Published, End::Nothing, Some("published before, and now: nothing")),
        (Expected::Published, end(a()), Some("published before, and now: list: gap spelling")),
        (Expected::Published, broken(), Some("published before, and now: exit status")),
        (Expected::Nothing, End::Nothing, None),
        (Expected::Nothing, End::Published, Some(better)),
        (Expected::Nothing, end(a()), Some("expected nothing to publish, and now: list")),
        (of(a()), end(a()), None),
        (of(a()), End::Published, Some(better)),
        (of(a()), End::Nothing, Some("and now: nothing")),
        (of(a()), end(b()), Some("and now: list: gap proof")),
        (
            of(a()),
            end(c()),
            Some("step:stay; and now: list: gap spelling (sema_no_member), step:none"),
        ),
        (of(a()), broken(), Some("and now: exit status")),
    ] {
        let got = judge(&expected, &end);
        let as_said = match (&got, said) {
            (Ok(()), None) => true,
            (Err(why), Some(said)) => why.contains(said),
            _ => false,
        };
        if !as_said {
            return Err(format!("{expected:?} with {end:?}: {got:?}, not {said:?}"));
        }
    }
    Ok(())
}

fn a_row_and_a_directory_go_together() -> Result<(), String> {
    let all = |ids: &[&str]| ids.iter().map(|&id| id.to_owned()).collect::<Vec<_>>();
    for (rows, dirs, said) in [
        (&["a", "b"][..], &["b", "a"][..], None),
        (&["a"], &["a", "b"], Some("cases/b has no row")),
        (&["a", "b"], &["a"], Some("the row b has no directory")),
        (&["a", "a"], &["a"], Some("two rows have one id")),
        (&[], &[], Some("the suite is empty")),
    ] {
        let got = table::agree(&all(rows), &all(dirs));
        if got.as_ref().err().map(String::as_str) != said {
            return Err(format!("{rows:?} with {dirs:?}: {got:?}, not {said:?}"));
        }
    }
    Ok(())
}

fn a_row_says_all_it_has_to() -> Result<(), String> {
    let header = "id\tstandard\tflags\trounds\tneeds\tend\titem\tstep\tstatus\n";
    let item = "gap spelling (sema_no_member)";
    for (row, good) in [
        ("a\tc++17\t-\t3\t-\tpublished\t-\t-\tok".to_owned(), true),
        ("a\tc++17\t-DA -DB\t3\tboost\tpublished\t-\t-\tok".to_owned(), true),
        ("a\tc++17\t-\t3\t-\tnothing\t-\t-\tok".to_owned(), true),
        (format!("a\tc++17\t-\t3\t-\tlist\t{item}\tstep:stay\tdecision"), true),
        (format!("a\tc++17\t-\t3\t-\tlist\t{item}\tstep:none\towed:WP-100"), true),
        (format!("a\tc++17\t-\t3\t-\tlist\t{item}\tstep:none\towed:unassigned"), true),
        (format!("a\tc++17\t-\t3\t-\tlist\t{item}\tstep:stay\tlimit:spec/migrate.md"), true),
        // No status, or one that the end does not have.
        ("a\tc++17\t-\t3\t-\tpublished\t-\t-".to_owned(), false),
        ("a\tc++17\t-\t3\t-\tpublished\t-\t-\t".to_owned(), false),
        ("a\tc++17\t-\t3\t-\tpublished\t-\t-\towed:WP-100".to_owned(), false),
        (format!("a\tc++17\t-\t3\t-\tlist\t{item}\tstep:stay\tok"), false),
        (format!("a\tc++17\t-\t3\t-\tlist\t{item}\tstep:none\tdecision"), false),
        (format!("a\tc++17\t-\t3\t-\tlist\t{item}\tstep:stay\tlimit:spec/none.md"), false),
        (format!("a\tc++17\t-\t3\t-\tlist\t{item}\tstep:stay\towed:"), false),
        // No item, no step, no rounds.
        ("a\tc++17\t-\t3\t-\tlist\t-\tstep:none\towed:WP-100".to_owned(), false),
        (format!("a\tc++17\t-\t3\t-\tlist\t{item}\t-\towed:WP-100"), false),
        ("a\tc++17\t-\t-\t-\tpublished\t-\t-\tok".to_owned(), false),
    ] {
        let got = table::parse(&format!("{header}{row}\n"));
        if got.is_ok() != good {
            return Err(format!("`{row}`: {got:?}"));
        }
    }
    if table::parse("a\tc++17\t-\t3\t-\tpublished\t-\t-\tok\n").is_ok() {
        return Err("a table without its header was read".to_owned());
    }
    Ok(())
}
