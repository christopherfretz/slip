W='$BUILD/wt/472f/crates/slip_cli/'
def ed(f,pairs):
    s=open(W+f).read()
    for a,b in pairs:
        assert s.count(a)==1,(f,a,s.count(a)); s=s.replace(a,b)
    open(W+f,'w').write(s)
s=open(W+'src/migrate_run.rs').read()
i=s.index("/// Builds and stores the image of an edit set that no judge built."); j=s.index("\n}\n",i)+3
s=s[:i]+s[j:].lstrip('\n'); open(W+'src/migrate_run.rs','w').write(s)
ed('src/migrate_run.rs',[
('    let mut final_retained = RetainedSpellings::new();\n    let mut final_heads = HeadObligations::new();\n',''),
('        final_retained = retained;\n        final_heads = heads;\n',''),
('''    let judged = final_judged.as_ref().map(|(id, ..)| *id);
    if final_edit_set.as_ref().is_some_and(|(_, set)| judge_driver.withholds(set.state, judged)) {
        final_edit_set = None;
        "reader_not_accepted".clone_into(&mut final_stop_reason);
''','''    #[cfg(test)]
    passes::driver::unread(&mut final_judged);
    let judged = final_judged.as_ref().map(|(id, ..)| *id);
    let withheld = final_edit_set.as_ref().and_then(|(_, set)| {
        if judge_driver.withholds(set.state, judged) {
            return Some("reader_not_accepted");
        }
        // Only an image that verify read is published (`spec/migrate.md` §8.3).
        (set.state == SetState::Accepted && judged.is_none()).then_some("verify_rejected")
    });
    if let Some(stop) = withheld {
        final_edit_set = None;
        stop.clone_into(&mut final_stop_reason);
'''),
('''    if let Some((set_id, edit_set)) = &final_edit_set
        && published(edit_set, &final_stop_reason, final_judged.is_some())
    {
        if final_judged.is_none() {
            let retained = std::mem::take(&mut final_retained);
            final_judged = Some(build_image(&store, *set_id, edit_set, retained, &final_heads)?);
        }
        let (id, image, _) = final_judged.as_ref().expect("the image was just built");
        if image''','''    if let Some((_, edit_set)) = &final_edit_set
        && published(edit_set, &final_stop_reason, final_judged.is_some())
    {
        let (id, image, _) = final_judged.as_ref().expect("verify read the image");
        if image'''),
('final_judged.expect("the start-up gate built the image of an accepted set")','final_judged.expect("verify read the image")'),
])
ed('src/migrate_run/passes/driver.rs',[('''pub(in super::super) fn challenge(''','''/// WP-631. The run reaches its end with an accepted set of which verify read
/// no image.
pub(in super::super) fn unread<T>(judged: &mut Option<T>) {
    if std::env::var("WP530_CASE").is_ok_and(|case| case == "unread") {
        *judged = None;
    }
}

pub(in super::super) fn challenge(''')])
ed('tests/wp530_driver.rs',[('[(&str, &str); 10]','[(&str, &str); 11]'),
('''    ("wp571_an_unedited_replay_keeps_every_mover", "unedited"),
''','''    ("wp571_an_unedited_replay_keeps_every_mover", "unedited"),
    ("wp631_an_image_that_verify_did_not_read_is_withheld", "unread"),
'''),
('''                "unedited" => check_unedited(),
''','''                "unedited" => check_unedited(),
                "unread" => check_unread(),
'''),
('''fn run_with(
    case''','''/// The accepted set of the last round is not published without an image that
/// verify read, in any mode.
fn check_unread() {
    for (options, stop) in [
        (&["--judge-rounds", "0"][..], "verify_rejected"),
        (&["--judge-rounds", "3"], "verify_rejected"),
        (&LADDERS, "reader_not_accepted"),
    ] {
        let root = run_with("unread", ("WP530_CASE", "unread"), PLAIN, options);
        let summary = summary(&root);
        assert_eq!(field(&summary, "stop_reason"), stop, "{summary:?}");
        assert_eq!(summary.get("overlay"), Some(&Value::Null));
        assert!(rows(&summary, "changed_files").is_empty());
        assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "");
    }
}

fn run_with(
    case''')])
