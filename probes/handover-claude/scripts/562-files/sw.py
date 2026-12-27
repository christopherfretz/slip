W="$BUILD/wt/562/xtask/src/corpus/"
def ed(f,subs):
    s=open(W+f).read()
    for a,b in subs:
        assert s.count(a)==1,(f,s.count(a),a); s=s.replace(a,b)
    open(W+f,"w").write(s)
m='crate::corpus::target_tests::mu("%s")'
ed("target_tests.rs",[
('''pub fn no_verify_failure(point: &Value) -> bool {
    ["verify_rejected", "indeterminate"].iter().all(|outcome| {
''','''pub fn mu(n: &str) -> bool { std::env::var("MU562").as_deref() == Ok(n) }
pub fn no_verify_failure(point: &Value) -> bool {
    let list: &[&str] = if mu("rejected-ignored") { &["indeterminate"] } else if mu("indeterminate-ignored") { &["verify_rejected"] } else if mu("ownership-counts") { &["verify_rejected", "indeterminate", "unchanged_ownership"] } else if mu("not-checked-counts") { &["verify_rejected", "indeterminate", "unchanged_not_checked"] } else { &["verify_rejected", "indeterminate"] };
    if mu("missing-totals-pass") && point.get("totals").is_none() { return true; }
    list.iter().all(|outcome| {
'''),
("        && tests_clean\n        && no_verify_failure\n",'        && tests_clean\n        && (no_verify_failure || mu("met-ignores"))\n'),
("            verify_ok,\n            judge_wall",'            verify_ok || mu("slice-met"),\n            judge_wall'),
("migrated.passed && verify_ok &&",'migrated.passed && (verify_ok || mu("slice-exit")) &&'),
("        no_verify_failure(&a.migrated.point),\n",'        no_verify_failure(&a.migrated.point) || mu("tests-met"),\n'),
("Ok(migrated.passed && passed && no_verify_failure(&migrated.point))",'Ok(migrated.passed && passed && (no_verify_failure(&migrated.point) || mu("tests-exit")))'),
])
ed("targets.rs",[
("Ok(migrated.passed && target_tests::no_verify_failure(&migrated.point))",'Ok(migrated.passed && (target_tests::no_verify_failure(&migrated.point) || target_tests::mu("no-tests-exit")))'),
("if n.is_none() && ADDED_TOTALS.contains(&key) {",'if n.is_none() && ADDED_TOTALS.contains(&key) && !(target_tests::mu("added-totals") && key.starts_with("unchanged")) {'),
])
ed("migrate.rs",[
("    if let Some(VerifyVerdict::Rejected { cause }) = verify {\n        return (UnitOutcome::VerifyRejected",
 '    if let (false, Some(VerifyVerdict::Rejected { cause })) = ((%s && !ev.refusal_reasons.is_empty()) || %s, verify) {\n        return (UnitOutcome::VerifyRejected'%(m%"unedited-refusal-first",m%"unedited-rejected")),
])
