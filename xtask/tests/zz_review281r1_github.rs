// WP-281 FR1 re-check probes (not for merge).

/// The fan-in verdict refuses every non-success result of a needed job
/// (skipped, cancelled, failure) and an empty `needs`; the checkout that now
/// precedes it has no condition and no continue-on-error.
#[test]
fn zz281r1_check_refuses_every_non_success_need() {
    let (_, jobs) = workflow();
    let check = workflow_steps(job(&jobs, "check"));
    assert!(check[0].contains("uses: actions/checkout@"), "{}", check[0]);
    assert!(
        !check[0].contains("if:") && !check[0].contains("continue-on-error"),
        "{}",
        check[0]
    );
    let fixture = Fixture::empty("zz281r1-needs");
    let script = check[1].split_once("        run: |\n").unwrap().1;
    let script: Vec<_> =
        script.lines().map(|line| line.strip_prefix("          ").unwrap()).collect();
    for (results, passes) in [
        (r#"{"a":{"result":"success"},"b":{"result":"success"}}"#, true),
        (r#"{"a":{"result":"success"},"b":{"result":"skipped"}}"#, false),
        (r#"{"a":{"result":"cancelled"},"b":{"result":"success"}}"#, false),
        (r#"{"a":{"result":"failure"}}"#, false),
        (r#"{"a":{"result":""}}"#, false),
        ("{}", false),
    ] {
        let out = workflow_script(Command::new("bash"), fixture.root(), path_with(&fixture.path("bin")))
            .args(["-e", "-c", &script.join("\n")])
            .env("RESULTS", results)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), passes, "{results}");
    }
}
