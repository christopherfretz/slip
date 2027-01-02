//! `spec/landed/migrate/WP-951.md`, on items that no run makes yet.
use super::*;
use std::ffi::OsString;

/// The options of a run on a directory with a blank and a quote in its name.
fn run() -> MigrateRunArgs {
    let words = "migrate run --judged-control --judge-rounds 40 --from a::old \
                 --to neu --db x=/w/cdb.json --db y=/w/two.json --readonly /w/src/dep --store /w/store \
                 --summary /w/summary.json --policy /w/policy -j 2 --memory 7000000";
    let mut words: Vec<OsString> = words.split_whitespace().map(Into::into).collect();
    words.extend(["--owned".into(), "/w/it's src".into()]);
    let read = args::parse(&words);
    let Ok(args::Invocation::MigrateRun(run)) = read else { panic!("{read:?}") };
    run
}

fn side(n: u8, name: &str, kind: KeyKind, (moves, owned): (bool, bool)) -> Side {
    Side {
        key: Digest([n; 32]),
        label: Some(name.into()),
        path: Some(name.split("::").map(Into::into).collect()),
        kind: Some(kind),
        moves,
        rival: true,
        owned,
    }
}

const MOVES: (bool, bool) = (true, true);
const OWNED: (bool, bool) = (false, true);
const READ_ONLY: (bool, bool) = (false, false);

fn cause<'a>(class: &'a str, sides: &[Side]) -> Cause<'a> {
    let (id, sides) = ("0123456789abcdef", sides.to_vec());
    Cause { id, class, sides, evidence: "ee", ..Cause::default() }
}

fn of(cause: &Cause<'_>, taken: &[&str], cxx20: bool) -> Vec<Resolution> {
    let (args, names) = (run(), Names::of(taken));
    Rules {
        args: &args,
        kept: BTreeMap::new(),
        names: &names,
        root: "old",
        cxx20,
        names_waived: false,
    }
    .of(cause)
}

/// Each entry in a few words: its line, else its step, and its marks.
fn said(all: &[Resolution]) -> Vec<String> {
    let one = |r: &Resolution| {
        let line = r.line.clone().unwrap_or_else(|| r.step.into());
        let mark = if r.workaround { " !" } else { "" };
        format!("{line}{mark}{}", r.needs.map(|id| format!(" [{id}]")).unwrap_or_default())
    };
    all.iter().map(one).collect()
}

#[test]
fn wp951_each_owned_side_of_a_collision_has_a_rename_the_movers_first() {
    // The destination's entity has the smaller key.
    let there = side(1, "neu::f", KeyKind::Variable, OWNED);
    let here = side(2, "a::old::f", KeyKind::Function, MOVES);
    for class in ["collision/declaration", "collision/binding"] {
        let both = of(&cause(class, &[there.clone(), here.clone()]), &[], false);
        let lines =
            ["rename a::old::f f_old function", "rename neu::f f_old variable", "stay a::old::f"];
        assert_eq!(said(&both), lines, "{class}");
        assert!(both.iter().all(|r| r.command.is_some() == (r.step == "rename")));
    }
    // One that is only read has none.
    let there = Side { owned: READ_ONLY.1, ..there };
    let one = of(&cause("collision/declaration", &[there, here]), &[], false);
    assert_eq!(said(&one), ["rename a::old::f f_old function", "stay a::old::f"]);
}

/// The command is printed for a class too, and it comes first: a rename resolves the
/// cause.
#[test]
fn wp951_a_rename_of_a_class_and_of_a_cxx20_reader_comes_first() {
    let class = side(1, "a::old::T", KeyKind::Class, MOVES);
    let there = side(2, "neu::T", KeyKind::Class, READ_ONLY);
    let all = of(&cause("collision/declaration", &[class, there]), &[], false);
    assert_eq!(said(&all), ["rename a::old::T T_old class", "stay a::old::T"]);
    let command = all[0].command.as_ref().unwrap();
    let start = "slip rename --from a::old::T --to T_old --kind class --free-in neu ";
    assert!(command.starts_with(start), "{command}");

    let f = side(1, "a::old::f", KeyKind::FunctionTemplate, MOVES);
    let all = of(&cause("collision/declaration", &[f]), &[], true);
    assert_eq!(said(&all), ["rename a::old::f f_old function", "stay a::old::f"]);
    // No gap is left to name, whatever the readers are compiled as.
    for cxx20 in [false, true] {
        assert_eq!(gaps(all.iter(), cxx20), Value::Array(Vec::new()));
    }
}

/// The mover around the place is not what the name is bound to, so a rename of it
/// leaves the cause.
#[test]
fn wp951_only_what_competes_for_the_name_has_a_rename() {
    let around = Side { rival: false, ..side(1, "a::old::f", KeyKind::Function, MOVES) };
    let there = side(2, "g", KeyKind::Function, OWNED);
    for class in ["collision/binding", "proof"] {
        let all = of(&cause(class, std::slice::from_ref(&around)), &[], false);
        assert_eq!(all.iter().map(|r| r.step).collect::<Vec<_>>(), ["stay"], "{class}");
    }
    let all = of(&cause("collision/binding", &[around, there]), &[], false);
    assert_eq!(said(&all), ["rename g g_old function", "stay a::old::f"]);
}

#[test]
fn wp951_what_no_command_can_name_has_no_rename() {
    let f = side(1, "a::old::f", KeyKind::Function, MOVES);
    for no in [
        Side { path: None, ..f.clone() },
        Side { kind: Some(KeyKind::ClassTemplate), ..f.clone() },
        Side { kind: Some(KeyKind::Alias), ..f.clone() },
        Side { kind: None, ..f.clone() },
    ] {
        assert_eq!(said(&of(&cause("collision/binding", &[no]), &[], false)), ["stay a::old::f"]);
    }
    // A label that the policy does not read back is a key.
    for label in [None, Some("a::old::f#1".into()), Some("a::old::f ".into())] {
        let odd = Side { label, path: None, ..f.clone() };
        let stay = format!("stay @{}", "01".repeat(32));
        assert_eq!(said(&of(&cause("collision/binding", &[odd]), &[], false)), [stay]);
    }
}

#[test]
fn wp951_a_proposed_name_is_free_or_there_is_none() {
    let f = side(1, "a::old::f", KeyKind::Function, MOVES);
    let first = |taken: &[&str]| {
        said(&of(&cause("collision/binding", std::slice::from_ref(&f)), taken, false))
    };
    assert_eq!(first(&["f_old"])[0], "rename a::old::f f_old_2 function");
    assert_eq!(first(&["f_old", "f_old_2", "f_old_4"])[0], "rename a::old::f f_old_3 function");
    let all: Vec<_> = (2..=9).map(|n| format!("f_old_{n}")).collect();
    let all: Vec<_> = all.iter().map(String::as_str).chain(["f_old"]).collect();
    assert_eq!(first(&all), ["stay a::old::f"]);
    let names = Names::of(&[]);
    for (name, root, new) in
        [("f_", "old", "f_old"), ("f__", "old", "f_old"), ("f", "_old", "f_old")]
    {
        assert_eq!(names.free(name, root).as_deref(), Some(new));
    }
}

/// `slip rename` is of every function of the name, so one that is only read stops
/// it. A variable of that name does not.
#[test]
fn wp951_a_name_that_is_declared_in_a_file_only_read_has_no_rename() {
    let f = side(1, "a::old::f", KeyKind::Function, MOVES);
    let v = side(1, "a::old::f", KeyKind::Variable, MOVES);
    let (args, mut names) = (run(), Names::default());
    names.foreign.insert((true, ["a", "old", "f"].map(|p| p.as_bytes().to_vec()).to_vec()));
    let rules = Rules {
        args: &args,
        kept: BTreeMap::new(),
        names: &names,
        root: "old",
        cxx20: false,
        names_waived: false,
    };
    assert_eq!(said(&rules.of(&cause("collision/binding", &[f]))), ["stay a::old::f"]);
    assert_eq!(rules.of(&cause("collision/binding", &[v])).len(), 2);
}

/// The rule that keeps a waiver from a real difference, from the finding of verify
/// to the steps.
#[test]
fn wp951_a_proof_item_with_differing_rows_has_no_waive() {
    use slip_model::verdict::{Site as Mark, Where};
    let image = Overlay {
        edits: Digest([0; 32]),
        files: Vec::new(),
        spellings: Vec::new(),
        heads: Vec::new(),
        spelling_roles: Vec::new(),
        residue: Vec::new(),
    };
    let mark = |what: &str| Mark { what: what.into(), ..Mark::default() };
    let found = |kind, digests: [u8; 2], causes: [&str; 2]| Finding {
        kind,
        key: Some(Digest([7; 32])),
        file: b"/src/t.h".to_vec(),
        pre: Some(Digest([digests[0]; 32])),
        post: Some(Digest([digests[1]; 32])),
        name: "old::f".into(),
        location: Some(Where { pre: mark(causes[0]), post: mark(causes[1]) }),
    };
    let steps = |findings: &[Finding]| {
        let row = |(n, f): (usize, &Finding)| {
            let about = About::finding(n, f, &image);
            let reader = Some(Digest([u8::try_from(n).unwrap(); 32]));
            let row = Row::new(reader, Class::Proof, about.kind());
            Row { at: Some(At::Key(Digest([7; 32]))), equal: about.equal, ..row }
        };
        let rows = findings.iter().enumerate().map(row).collect();
        let items = group(rows, &ToString::to_string);
        let [item] = &items[..] else { panic!("{items:?}") };
        let cause = Cause { equal: item.equal, ..cause("proof", &[]) };
        of(&cause, &[], false).iter().map(|r| r.step).collect::<Vec<_>>()
    };
    let open = FindingKind::Indeterminate;
    let equal = found(open, [1, 1], ["why", "why"]);
    assert_eq!(steps(std::slice::from_ref(&equal)), ["waive"]);
    assert_eq!(steps(&[equal.clone(), equal.clone()]), ["waive"]);
    for differs in [
        found(open, [1, 2], ["why", "why"]),
        found(open, [1, 1], ["why", "other"]),
        found(open, [1, 1], ["", ""]),
        Finding { location: None, ..equal.clone() },
        Finding { post: None, ..equal.clone() },
    ] {
        assert!(steps(std::slice::from_ref(&differs)).is_empty(), "{differs:?}");
        // One such row among others is enough.
        assert!(steps(&[equal.clone(), differs.clone()]).is_empty(), "{differs:?}");
    }
    let changed = Finding { kind: FindingKind::Changed, ..equal.clone() };
    assert!(steps(std::slice::from_ref(&changed)).is_empty());
}

#[test]
fn wp951_what_is_no_collision_has_no_true_resolution() {
    let f = side(1, "a::old::f", KeyKind::Function, MOVES);
    for class in ["spelling", "unattributed"] {
        assert_eq!(
            said(&of(&cause(class, std::slice::from_ref(&f)), &[], false)),
            ["stay a::old::f !"]
        );
        assert!(to_file(class) && of(&cause(class, &[]), &[], false).is_empty());
    }
    let budget = of(&cause("search_budget", std::slice::from_ref(&f)), &[], false);
    assert_eq!(said(&budget), ["stay a::old::f !", "rerun"]);
    assert!(budget[1].effect.ends_with("`--judge-rounds` than 40"), "{budget:?}");
    let mut proof = cause("proof", &[f]);
    let lines = ["stay a::old::f !", "rename a::old::f f_old function !"];
    assert_eq!(said(&of(&proof, &[], false)), lines);
    // Only a proof can be waived, and a waiver is never proposed.
    proof.equal = true;
    let all = of(&proof, &[], false);
    assert_eq!(said(&all)[..2], lines);
    let waive = all[2].line.as_ref().unwrap();
    assert!(waive.starts_with("waive 0123456789abcdef ee \""), "{waive}");
    let alone = Cause { sides: Vec::new(), ..proof.clone() };
    assert!(proposed([&of(&alone, &[], false)[..]].into_iter(), "").is_empty());
    let binding = Cause { class: "collision/binding", ..proof };
    assert!(of(&binding, &[], false).iter().all(|r| r.step != "waive"));
}

/// WP-1134: the stays of the notes come behind the steps that the item has, `rerun` among them,
/// and one that is there is not added again.
#[test]
fn wp1134_the_stays_of_the_notes_come_last_and_once() {
    let [f, g, h] = [(1, "old::f"), (2, "old::g"), (3, "old::h")]
        .map(|(n, name)| side(n, name, KeyKind::Function, MOVES));
    let (args, names) = (run(), Names::of(&[]));
    let rules = Rules {
        args: &args,
        kept: BTreeMap::new(),
        names: &names,
        root: "old",
        cxx20: false,
        names_waived: false,
    };
    let noted = vec![g, f.clone(), h];
    for (class, own) in [
        ("spelling", &["rerun", "stay old::f !"][..]),
        ("collision/declaration", &["rerun", "rename old::f f_old function", "stay old::f"]),
    ] {
        let cause = Cause { noted: noted.clone(), ..cause(class, std::slice::from_ref(&f)) };
        let mut steps = vec![rerun(&["::f".into()], 1)];
        steps.extend(rules.of(&cause));
        rules.add_noted(&cause, &mut steps);
        assert_eq!(said(&steps), [own, &["stay old::g !", "stay old::h !"]].concat());
    }
}

/// The command has the run's own database, files and store, and `slip rename`
/// reads it.
#[test]
fn wp951_the_command_line_is_that_of_the_run() {
    let a = run();
    let (words, line) = rename_command(&a, 1, ("a::old::f", "f_old", Some("function"))).unwrap();
    let Ok(args::Invocation::Rename(rename)) = args::parse(&words) else { panic!("{words:?}") };
    assert_eq!(rename.source, a.source);
    assert_eq!((&rename.run.store, rename.run.jobs), (&a.run.store, Some(2)));
    assert_eq!(rename.run.memory, Some(7_000_000));
    assert_eq!(rename.output, Some(args::ApplyAction::Write));
    let end = " --owned '/w/it'\\''s src' --readonly /w/src/dep --store /w/store -j 2 \
               --memory 7000000 --write";
    let start = "slip rename --from a::old::f --to f_old --kind function --free-in neu --db x=/w/cdb.json \
                 --db y=/w/two.json";
    assert_eq!(line, format!("{start}{end}"));
    // Every name is free in a destination that no file declares, and `slip rename`
    // does not take such a one.
    let (_, line) = rename_command(&a, 0, ("a::old::f", "f_old", Some("function"))).unwrap();
    assert_eq!(line, format!("{}{end}", start.replace(" --free-in neu", "")));
}

#[test]
fn wp951_the_rename_command_has_every_option_of_the_run() {
    let words = "migrate run --judged-control --from a::old --to neu --db /w/cdb.json \
                 --owned /w/src --owned /w/more --readonly /w/src/dep --readonly /w/sys \
                 --unobserved /w/unseen.h --store /w/store -j 3 \
                 --memory 7000000 --observer-memory 6000000 --observer-timeout 50 \
                 --estimate-base 4000 --estimate-per-byte 30 --worker-jobs 2 --worker-stack 2000000";
    let words: Vec<OsString> = words.split_whitespace().map(Into::into).collect();
    let read = args::parse(&words);
    let Ok(args::Invocation::MigrateRun(a)) = read else { panic!("{read:?}") };
    let (words, _) = rename_command(&a, 1, ("a::old::f", "f_old", Some("function"))).unwrap();
    let Ok(args::Invocation::Rename(rename)) = args::parse(&words) else { panic!("{words:?}") };
    assert_eq!(rename.source, a.source);
    let files = &rename.options;
    assert_eq!((&files.owned, &files.readonly), (&a.owned, &a.readonly));
    // Two fields of a `migrate run` are no options.
    let RunArgs { symbols, trial_friend_lines, .. } = a.run.clone();
    assert_eq!(RunArgs { symbols, trial_friend_lines, ..rename.run }, a.run);
}

#[test]
fn wp951_the_steps_files_have_each_line_once() {
    let f = side(1, "a::old::f", KeyKind::Function, MOVES);
    let long = Side { label: Some("a::old::f(long)".into()), ..f.clone() };
    let g = side(2, "a::old::g", KeyKind::Alias, MOVES);
    let h = side(3, "a::old::h", KeyKind::Alias, MOVES);
    let all = [("collision/binding", f), ("collision/binding", long.clone()), ("spelling", long)];
    let all = all.into_iter().chain([("spelling", g.clone()), ("spelling", g), ("spelling", h)]);
    let all: Vec<_> = all.map(|(class, side)| of(&cause(class, &[side]), &[], false)).collect();
    let given = "# why\nstay  ::a::old::h # known\nstay b";
    let lines = proposed(all.iter().map(|r| &r[..]), given);
    // `f` is renamed, so no line names it a second time.
    assert_eq!(lines, ["rename a::old::f f_old function", "stay a::old::g"]);
    assert_eq!(next(given, "stay c\n"), format!("{given}\nstay c\n"));
    assert_eq!(next("", "stay c\n"), "stay c\n");
    assert_eq!(next("stay b\n", ""), "stay b\n");
}

/// WP-980 §1. The line has the name only if that binds what stays with the name, and
/// nothing else. A mover that the policy cannot name at all has no line.
#[test]
fn wp980_a_line_names_what_stays_and_nothing_else() {
    let key = |n| Digest([n; 32]);
    let entry = |line: &str| Policy::parse(line).unwrap().entries.remove(0);
    let bound_to = |line: &str, bound: &[u8]| PinNames {
        by_name: Some((entry(line), bound.iter().copied().map(key).collect())),
        by_id: true,
    };
    let nameless = |by_id| PinNames { by_name: None, by_id };
    let lines = |kept: &[u8], names: &[(u8, PinNames)]| -> Vec<_> {
        let names = names.iter().map(|(n, of)| (key(*n), of.clone())).collect();
        let lines = stay_lines(&kept.iter().copied().map(key).collect(), &names);
        lines.into_iter().map(|(key, line)| (key.0[0], line)).collect()
    };
    let id = |n| (n, format!("stay @{}", key(n)));
    let f = |n| (n, "stay old::f".to_owned());
    let both = [(1, bound_to("stay old::f", &[1, 2])), (2, bound_to("stay old::f", &[1, 2]))];
    // The name binds what moves too.
    assert_eq!(lines(&[1], &both), [id(1)]);
    // All that it binds stays.
    assert_eq!(lines(&[1, 2], &both), [f(1), f(2)]);
    // Something else with this name stays, and the name does not bind it.
    let other = [(1, bound_to("stay old::f", &[1])), (2, bound_to("stay old::f", &[1]))];
    assert_eq!(lines(&[1, 2], &other), [id(1), id(2)]);
    assert_eq!(lines(&[1], &other), [f(1)]);
    // The policy refuses the name, and then the id too.
    assert_eq!(lines(&[1, 2, 3], &[(1, nameless(true)), (2, nameless(false))]), [id(1)]);
}
