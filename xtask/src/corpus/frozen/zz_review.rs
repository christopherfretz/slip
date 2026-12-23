//! Tests of the ledger and of its limits (WP-586 sections 3 and 5).

use super::*;

/// The barrier is for the newest of all entries, not for one of them.
#[test]
fn zz_a_step_waits_for_the_newest_of_several_entries() {
    let m = Migrated::new();
    let run = m.run();
    let _reaper = m.reaper(&run);
    let mut frozen = m.prepare(&run).unwrap().frozen.unwrap();
    let names: Vec<String> = frozen.files.keys().cloned().collect();
    for name in &names {
        frozen.put(&m.side, name, SystemTime::now()).unwrap();
    }
    assert!(names.len() > 1, "{names:?}");
    for name in names {
        let (s, ns) = frozen.clock.now().unwrap().ctime;
        let ahead = ns + 50_000_000;
        let ahead = (s + ahead / 1_000_000_000, ahead % 1_000_000_000);
        let real = frozen.ledger.entries[&name].0.ctime;
        frozen.ledger.entries.get_mut(&name).unwrap().0.ctime = ahead;
        let mut began = None;
        // The entry is not the file's any more, so the step itself is an error.
        frozen
            .step(&m.side, "a step", || {
                began = Some(frozen.clock.now()?.ctime);
                Ok(())
            })
            .unwrap_err();
        assert!(began.unwrap() > ahead, "{name}: {began:?} {ahead:?}");
        frozen.ledger.entries.get_mut(&name).unwrap().0.ctime = real;
    }
}

/// A frozen file that cannot be looked at is not a file that is as it was.
#[test]
fn zz_a_frozen_file_behind_a_link_to_itself_is_an_error() {
    let m = Migrated::new();
    m.write("src/extra.mk", "t:\n\tmv include k && ln -s include include\n");
    let error = m.build(&m.run(), |b| b.build("t", &BTreeSet::new())).map(|b| b.ok).unwrap_err();
    assert_part(&error, "frozen-changed: ");
    assert_part(&error, "build/include/made.inc (");
    assert_part(&error, "(found after the build of t)");
}

/// A tool that a later build makes again runs its generator again.
#[test]
fn zz_a_tool_built_again_runs_its_generator_and_fails() {
    let m = Migrated::new();
    m.write("src/extra.mk", "late: age\n\t$(MAKE) tiny\nage:\n\trm tool\n");
    let error = m
        .build(&m.run(), |b| {
            assert!(b.build("tiny", &BTreeSet::new())?.ok);
            b.build("late", &BTreeSet::new())
        })
        .map(|b| b.ok)
        .unwrap_err();
    assert_part(&error, "frozen-changed: build/include/made.inc (");
    assert_part(&error, "(found after the build of late)");
}

/// Section 5: an option that leads the owned name to another file is not seen.
/// The run passes and the object has the other value.
#[test]
fn zz_known_limit_an_option_over_the_owned_name_is_not_seen() {
    let options = [
        ("plain", "", "is 2"),
        ("ivfs", "-ivfsoverlay other.json", "is 3"),
        ("vfs", "-vfsoverlay other.json", "is 3"),
        ("cc1", "-Xclang -ivfsoverlay -Xclang other.json", "is 3"),
        ("remap", "-Xclang -remap-file -Xclang 'include/made.inc;other.inc'", "is 3"),
    ];
    let m = Migrated::new();
    let mut rules = "other:\n\techo '#define MADE 3' > other.inc\n\techo '{\"version\": 0, \
                     \"roots\": [{\"type\": \"file\", \"name\": \"$(CURDIR)/include/made.inc\", \
                     \"external-contents\": \"$(CURDIR)/other.inc\"}]}' > other.json\n"
        .to_owned();
    for (name, option, _) in options {
        let _ = std::fmt::Write::write_fmt(
            &mut rules,
            format_args!(
                "{name}.o: other\n\tclang++-19 {option} -I$(CURDIR)/include -Iinclude \
             -c ../src/v.cpp -o $@\n"
            ),
        );
    }
    m.write("src/extra.mk", &rules);
    m.write(
        "src/v.cpp",
        "#include \"made.inc\"\n#define TEXT(x) #x\n#define SHOW(x) TEXT(x)\n\
         extern const char got[] = \"is \" SHOW(MADE);\n",
    );
    m.build(&m.run(), |builds| {
        for (name, _, expected) in options {
            let object = format!("{name}.o");
            let built = builds.build(&object, &BTreeSet::new())?;
            assert!(built.ok, "{object}: {:?}", built.failures);
            let bytes = fs::read(m.side.file("build").join(&object)).unwrap();
            assert!(
                bytes.windows(expected.len()).any(|w| w == expected.as_bytes()),
                "{object} has not the value `{expected}`"
            );
        }
        Ok(())
    })
    .unwrap();
}
