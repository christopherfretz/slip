use slip_model::json;

use super::*;
use crate::case_scratch::Scratch;

/// A plan with the golden one's rows of its first database, which is at the
/// second of the returned paths and has `text("-a")`.
fn plan_of(dir: &Scratch) -> (Plan, PathBuf) {
    let golden = json::parse(include_bytes!("../../../../slip_model/tests/golden/plan.json"));
    let mut plan = Plan::from_json(&golden.unwrap()).unwrap();
    plan.excluded.truncate(1);
    assert_eq!((plan.excluded[0].configuration, plan.excluded[0].entry), (0, 2));
    let at = dir.join("compile_commands.json");
    let database = &mut plan.configurations[0].database;
    database.path = at.as_os_str().as_bytes().to_vec();
    database.content = content_digest(text("-a").as_bytes());
    // The database has three entries.
    for observer in &mut plan.observers {
        observer.origins.retain(|origin| origin.configuration != 0 || origin.entry < 3);
    }
    // The others are not there: their entries are those of the plan.
    for (n, configuration) in plan.configurations.iter_mut().enumerate().skip(1) {
        configuration.database.path = dir.join(n.to_string()).as_os_str().as_bytes().to_vec();
    }
    (plan, at)
}

/// A database of three entries.
fn text(option: &str) -> String {
    let entry = r#"{"directory":"/src","file":"link","arguments":["cc","OPTION","link"]}"#;
    format!("[{}]", [entry; 3].join(",").replace("OPTION", option))
}

/// The entries of the plan for the database `at`, by observers.
fn origins(plan: &Plan, at: u64) -> u64 {
    let origins = plan.observers.iter().flat_map(|o| &o.origins);
    origins.filter(|origin| origin.configuration == at).count() as u64
}

/// `spec/landed/migrate/WP-713.md` §8: the command of an entry is read from
/// the database again, and one that changed since the plan says nothing of
/// it. Then the entry is there without a command, which holds every image.
#[test]
fn wp713_a_database_that_changed_since_the_plan_has_no_commands() {
    let dir = Scratch::in_test_root_or_temp("wp713-database").unwrap();
    let (plan, at) = plan_of(&dir);
    let command = |option: &str| {
        fs::write(&at, text(option)).unwrap();
        let all = of_plan(&plan).unwrap();
        let [outside] = all.outside() else { panic!("{all:?}") };
        assert_eq!(outside.main, b"/src/link");
        outside.command.clone().map(|command| command.argv).map_err(|none| none.kind)
    };
    let argv = ["cc", "-a", "link"].map(|word| word.as_bytes().to_vec());
    assert_eq!(command("-a"), Ok(argv.to_vec()));
    assert_eq!(command("-b"), Err(Kind::DatabaseChanged));
}

/// WP-862 §2: an entry of the database that the plan does not have stops the
/// run, for nothing would ever ask its command.
#[test]
fn wp862_a_plan_that_does_not_hold_every_entry_stops_the_run() {
    let dir = Scratch::in_test_root_or_temp("wp862-entries").unwrap();
    let (mut plan, at) = plan_of(&dir);
    fs::write(&at, text("-a")).unwrap();
    assert_eq!(origins(&plan, 0), 2);
    let all = of_plan(&plan).unwrap();
    let others: u64 = (1..plan.configurations.len() as u64).map(|n| origins(&plan, n)).sum();
    assert_eq!(all.entries(), 3 + others);
    assert_eq!((all.observers().len(), all.outside().len()), (plan.observers.len(), 1));
    plan.excluded.clear();
    let why = of_plan(&plan).unwrap_err();
    let expected = format!(
        "the plan does not hold every entry of {}: 2 of 3 (commands_do_not_add_up)",
        at.display()
    );
    assert_eq!(why, expected);
}

/// WP-862 §2: a database that changed since the plan stops nothing. Its entries
/// are those of the plan, each without a text, and the run names the file.
#[test]
fn wp862_a_database_that_changed_is_counted_and_named() {
    let dir = Scratch::in_test_root_or_temp("wp862-changed").unwrap();
    let (plan, at) = plan_of(&dir);
    fs::write(&at, text("-a")).unwrap();
    let name = at.display().to_string();
    let before = of_plan(&plan).unwrap();
    assert!(!before.changed().contains(&name));
    // One entry more, and then no file at all.
    fs::write(&at, text("-a").replacen('[', "[{},", 1)).unwrap();
    for there in [true, false] {
        if !there {
            fs::remove_file(&at).unwrap();
        }
        let all = of_plan(&plan).unwrap();
        assert!(all.changed().contains(&name), "{:?}", all.changed());
        assert_eq!(all.entries(), before.entries());
        let [outside] = all.outside() else { panic!("{all:?}") };
        let none = outside.command.as_ref().unwrap_err();
        assert_eq!(none.kind, Kind::DatabaseChanged);
        assert_eq!(none.why, "the database changed since the plan: plan again");
    }
}
