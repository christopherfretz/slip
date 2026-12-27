use slip_model::json;

use super::*;
use crate::case_scratch::Scratch;

/// `spec/landed/migrate/WP-713.md` §8: the command of an entry is read from
/// the database again, and one that changed since the plan says nothing of
/// it. Then the entry is there without a command, which holds every image.
#[test]
fn wp713_a_database_that_changed_since_the_plan_has_no_commands() {
    let dir = Scratch::in_test_root_or_temp("wp713-database").unwrap();
    let golden = json::parse(include_bytes!("../../../../slip_model/tests/golden/plan.json"));
    let mut plan = Plan::from_json(&golden.unwrap()).unwrap();
    let at = dir.join("compile_commands.json");
    let text = |option: &str| {
        let entry = r#"{"directory":"/src","file":"link","arguments":["cc","OPTION","link"]}"#;
        format!("[{}]", [entry; 3].join(",").replace("OPTION", option))
    };
    plan.excluded.truncate(1);
    assert_eq!((plan.excluded[0].configuration, plan.excluded[0].entry), (0, 2));
    let database = &mut plan.configurations[0].database;
    database.path = at.as_os_str().as_bytes().to_vec();
    database.content = content_digest(text("-a").as_bytes());
    let run = RunArgs {
        store: PathBuf::new(),
        jobs: None,
        only: Vec::new(),
        limit: None,
        memory: None,
        observer_memory: None,
        observer_timeout: None,
        estimate_base: None,
        estimate_per_byte: None,
        worker_jobs: 1,
        worker_stack: 1,
        symbols: None,
        symbols_compilers: None,
        trial_friend_lines: false,
    };
    let command = |option: &str| {
        fs::write(&at, text(option)).unwrap();
        let (mut taken, left) = of_plan(&plan, &run);
        assert_eq!((taken.len(), left.len()), (1, 0));
        let outside = taken.remove(0);
        assert_eq!(outside.main, b"/src/link");
        outside.command.map(|command| command.argv)
    };
    let argv = ["cc", "-a", "link"].map(|word| word.as_bytes().to_vec());
    assert_eq!(command("-a"), Ok(argv.to_vec()));
    assert_eq!(command("-b"), Err(String::new()));
}
