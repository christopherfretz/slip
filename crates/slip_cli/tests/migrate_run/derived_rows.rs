//! Derived and indeterminate rows at the publication gate
//! (`docs/wp/WP-609.md`, `spec/migrate.md` §8, `spec/verify.md` §4 step 3).
//!
//! A row that says that something changed rejects its reader, on whatever unit
//! it is, and so does a recorded part that differs. The proof is the program:
//! each one is compiled and run before the move and, when the run publishes a
//! change of it, after.
//!
//! The programs are the text files in `derived_rows/`. A program begins with
//! `//== <name> <standard> <before> <after>`: its exit value before the move
//! and after, `-` for an after where nothing is published, `unlinked` for a
//! program that does not link. An after `<ordinary>/<ladders>` says it for
//! each mode where the two differ. `//stay` lines are its lines of the policy,
//! `//cause` lines say why the digest does not cover it, and `//-- <file>`
//! begins each file of a program that has several. A file `../<name>` is
//! outside the owned tree: the migration reads it and may not edit it.
//!
//! All programs of one text file are the readers of one migration of
//! `llvm::sys` to `llvm::msys`, which costs a fraction of one migration
//! each. Every program is in a namespace of its own name, has files of its
//! own and is judged alone, so that one reader's rejection cannot hide
//! another's wrong image.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use super::*;

/// The exit value of a program; `None` when it does not link.
type Exit = Option<i32>;

struct Program<'a> {
    name: &'a str,
    standard: &'a str,
    before: Exit,
    /// In the ordinary mode and with site ladders; `None` when nothing of the
    /// program is published.
    after: [Option<Exit>; 2],
    stay: Vec<&'a str>,
    /// The causes of its `indeterminate` rows, sorted.
    causes: Vec<&'a str>,
    /// By path from the owned tree: `<program>.cpp`, `<program>_<file>`, or
    /// `../<program>_<file>`.
    files: Vec<(String, String)>,
}

fn programs(fixture: &str) -> Vec<Program<'_>> {
    let exit = |s: &str| (s != "unlinked").then(|| s.parse().unwrap());
    let mut out: Vec<Program<'_>> = Vec::new();
    for line in fixture.lines() {
        if let Some(head) = line.strip_prefix("//== ") {
            let [name, standard, before, after] =
                head.split(' ').collect::<Vec<_>>().try_into().expect(head);
            out.push(Program {
                name,
                standard,
                before: exit(before),
                after: after
                    .split_once('/')
                    .map_or([after; 2], |(ordinary, ladders)| [ordinary, ladders])
                    .map(|after| (after != "-").then(|| exit(after))),
                stay: Vec::new(),
                causes: Vec::new(),
                files: Vec::new(),
            });
            continue;
        }
        // Before the first program: what the file is about.
        let Some(program) = out.last_mut() else { continue };
        if line.starts_with("//stay ") {
            program.stay.push(&line[2..]);
        } else if let Some(cause) = line.strip_prefix("//cause ") {
            program.causes.push(cause);
        } else if let Some(file) = line.strip_prefix("//-- ") {
            let (dir, file) = file.strip_prefix("../").map_or(("", file), |f| ("../", f));
            program.files.push((format!("{dir}{}_{file}", program.name), String::new()));
        } else {
            if program.files.is_empty() {
                program.files.push((format!("{}.cpp", program.name), String::new()));
            }
            let text = &mut program.files.last_mut().unwrap().1;
            text.push_str(line);
            text.push('\n');
        }
    }
    out
}

fn is_source(file: &str) -> bool {
    Path::new(file).extension().is_some_and(|e| e == "cpp")
}

/// Compiles, links and runs every program `wanted` holds of, four at a time.
fn exits(
    root: &Path,
    programs: &[Program<'_>],
    image: Option<&Path>,
    wanted: impl Fn(&Program<'_>) -> bool + Sync,
) -> Vec<Option<Exit>> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some((i, p)) =
            Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, programs.get(i)?)))
        {
            if wanted(p) {
                done.push((i, exit(root, p, image)));
            }
        }
        done
    };
    let mut all = vec![None; programs.len()];
    thread::scope(|s| {
        let workers: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        for worker in workers {
            for (i, exit) in worker.join().unwrap() {
                all[i] = Some(exit);
            }
        }
    });
    all
}

fn exit(root: &Path, program: &Program<'_>, image: Option<&Path>) -> Exit {
    let executable = root.join(program.name);
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={}", program.standard)).arg("-w");
    if let Some(vfs) = image {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    for (file, _) in &program.files {
        if is_source(file) {
            clang.arg(root.join("src").join(file));
        }
    }
    let output = clang.arg("-o").arg(&executable).output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        assert!(
            !errors.contains(" error: ") || errors.contains("linker command failed"),
            "{errors}"
        );
        return None;
    }
    let code = proc::program(&executable).status().unwrap().code().expect("the program crashed");
    fs::remove_file(executable).unwrap();
    Some(code)
}

/// Runs the programs of `fixture` as one migration in the ordinary mode and
/// one with site ladders, and compares each program's own result with what
/// its first line says, which must be `right` for this fixture. The program
/// `control_<...>` of a fixture moves and is right: it shows that the run
/// published, so that nothing of another program is a result.
fn check(tag: &str, fixture: &str, right: impl Fn(&Program<'_>) -> bool) {
    let programs = programs(fixture);
    let right = |p: &Program<'_>| if p.name.starts_with("control_") { moved(p) } else { right(p) };
    assert!(programs.iter().any(moved) || programs.iter().all(changed), "{tag}: no control");
    let root = test_root(&format!("wp609-{tag}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let mut entries = Vec::new();
    let mut policy = String::new();
    for p in &programs {
        assert!(right(p), "{tag}: {} does not belong here", p.name);
        for (file, text) in &p.files {
            fs::write(src.join(file), text).unwrap();
            if is_source(file) {
                let cdb = write_cdb_standard(
                    &src,
                    oracle::oracle().as_command_word(),
                    &[file],
                    p.standard,
                );
                let one = fs::read_to_string(cdb).unwrap();
                entries.push(one.trim().trim_matches(['[', ']']).trim().to_owned());
            }
        }
        for line in &p.stay {
            writeln!(policy, "{line}").unwrap();
        }
    }
    let db = root.join("compile_commands.json");
    fs::remove_file(src.join("compile_commands.json")).unwrap();
    fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    fs::write(root.join("policy"), &policy).unwrap();

    let before = exits(&root, &programs, None, |_| true);
    let mut wrong = Vec::new();
    for (p, exit) in programs.iter().zip(before) {
        if exit != Some(p.before) {
            wrong.push(format!("{}: before the move {exit:?}", p.name));
        }
    }
    let modes = [("ordinary", &[][..]), ("ladders", &["--site-ladders", "--judge-rounds", "20"])];
    for (i, (mode, flags)) in modes.into_iter().enumerate() {
        let at = |name: &str| root.join(format!("{mode}-{name}"));
        let mut args =
            os(&["migrate", "run", "--from", "llvm::sys", "--to", "llvm::msys", "-j", "4"]);
        args.extend(os(flags));
        for (flag, path) in [
            ("--db", db.clone()),
            ("--policy", root.join("policy")),
            ("--owned", src.clone()),
            ("--store", at("store")),
            ("--patch", at("patch")),
            ("--vfs", at("vfs.json")),
            ("--declared", at("declared")),
            ("--summary", at("summary.json")),
            ("--relative-to", src.clone()),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        for (file, _) in programs.iter().flat_map(|p| &p.files) {
            if file.starts_with("../") {
                args.extend(["--readonly".into(), src.join(file).into()]);
            }
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 0, "{tag} {mode}: {out}\n{err}");
        let patch = fs::read_to_string(at("patch")).unwrap();
        let changed: Vec<&str> = patch
            .lines()
            .filter_map(|l| l.strip_prefix("+++ "))
            .map(|l| l.rsplit('/').next().unwrap())
            .collect();
        let published =
            |p: &Program<'_>| p.files.iter().any(|(f, _)| changed.contains(&f.as_str()));
        let after = exits(&root, &programs, Some(&at("vfs.json")), published);
        for (p, exit) in programs.iter().zip(after) {
            if exit != p.after[i] {
                wrong.push(format!("{}, {mode}: published {exit:?}, not {:?}", p.name, p.after[i]));
            }
        }
    }
    assert!(wrong.is_empty(), "{tag}: {} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// The causes of the `indeterminate` rows that verify gives a program of one
/// file when nothing in it changes.
fn causes(root: &Path, program: &Program<'_>) -> Vec<String> {
    let root = root.join(format!("cause-{}", program.name));
    let [(file, text)] = &program.files[..] else { panic!("{}: several files", program.name) };
    let (pre, post) = (root.join("pre"), root.join("post"));
    for tree in [&pre, &post] {
        fs::create_dir_all(tree).unwrap();
        fs::write(tree.join(file), text).unwrap();
    }
    let db =
        write_cdb_standard(&pre, oracle::oracle().as_command_word(), &[file], program.standard);
    let slip = |command: &[&str], paths: &[(&str, &Path)]| {
        let mut args = os(command);
        args.extend(paths.iter().flat_map(|(flag, path)| [flag.into(), path.into()]));
        run_slip_env(&args, None)
    };
    let store = root.join("store");
    let (code, out, err) =
        slip(&["parse", "-j", "1"], &[("--db", &db), ("--owned", &pre), ("--store", &store)]);
    assert_eq!(code, 0, "{}: {out}\n{err}", program.name);
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).expect("a plan");
    let report = root.join("report.json");
    slip(
        &["verify", "-j", "1", "--findings", "1000", "--plan", plan],
        &[("--root", &pre), ("--post", &post), ("--store", &store), ("--report", &report)],
    );
    let report = json::parse(&fs::read(report).unwrap()).unwrap();
    let groups = get_field(get_field(&report, "findings").unwrap(), "groups").unwrap();
    let Value::Array(groups) = groups else { panic!("the groups are a list") };
    let mut causes: Vec<_> = groups
        .iter()
        .filter(|g| get_str(g, "kind") == Some("indeterminate"))
        .map(|g| get_str(g, "cause").expect("a cause").to_owned())
        .collect();
    causes.sort();
    causes.dedup();
    causes
}

/// Nothing of the program is published.
fn kept(p: &Program<'_>) -> bool {
    p.after == [None; 2]
}

/// The program is published and does what it did, in both modes.
fn moved(p: &Program<'_>) -> bool {
    p.after == [Some(p.before); 2]
}

/// What is published of the program does something else: a known wrong image.
fn changed(p: &Program<'_>) -> bool {
    !kept(p) && p.after.iter().flatten().all(|after| *after != p.before)
}

/// Some of the program stays, and nothing of it means anything else.
fn lost(p: &Program<'_>) -> bool {
    p.after.contains(&None) && p.after.iter().flatten().all(|after| *after == p.before)
}

#[test]
fn a_changed_row_rejects() {
    check("entity", include_str!("derived_rows/entity.txt"), kept);
    check("one-image", include_str!("derived_rows/one_image.txt"), kept);
    check("indeterminate", include_str!("derived_rows/indeterminate.txt"), kept);
}

/// No unit is exempt: what a lookup found is a row like any other.
#[test]
fn a_changed_row_of_an_operand_or_a_substitution_rejects() {
    check("closures", include_str!("derived_rows/closures_in_types.txt"), kept);
    let twins = |right: fn(&str) -> bool| {
        move |p: &Program<'_>| if right(p.name) { moved(p) } else { kept(p) }
    };
    let fixture = include_str!("derived_rows/unevaluated_lambdas.txt");
    check("lambdas", fixture, twins(|name| name.contains("_same_")));
    let fixture = include_str!("derived_rows/lookup_places.txt");
    check("places", fixture, twins(|name| name.starts_with("same_")));
    let fixture = include_str!("derived_rows/strings.txt");
    check("strings", fixture, twins(|name| name.starts_with("plain_")));
}

#[test]
fn a_recorded_part_that_differs_rejects() {
    check("recorded", include_str!("derived_rows/recorded_part_differs.txt"), |p| {
        if p.name.starts_with("plain_") { moved(p) } else { kept(p) }
    });
}

/// The row is on the unit WP-611 gives such a body (`spec/digest.md` §2.2).
/// Without that unit the change is in an operand unit, or in no row.
#[test]
fn a_body_of_a_local_type_rejects() {
    check("local-bodies", include_str!("derived_rows/local_bodies.txt"), kept);
}

#[test]
fn a_body_of_a_local_type_that_keeps_its_meaning_moves() {
    check("local-right", include_str!("derived_rows/local_bodies_right.txt"), moved);
}

/// The same in a function template.
#[test]
fn a_body_of_a_local_type_in_a_template_rejects() {
    let fixture = include_str!("derived_rows/local_bodies_in_templates.txt");
    check(
        "local-templates",
        fixture,
        |p| {
            if p.name.contains("_same_") { moved(p) } else { kept(p) }
        },
    );
}

/// The programs `form` of `front_end_errors.txt`: the compiler builds them, the
/// front end reports `error`, and nothing is published.
fn front_end_error(form: &str, error: &str) {
    let programs = programs(include_str!("derived_rows/front_end_errors.txt"));
    let programs: Vec<_> = programs
        .iter()
        .filter(|p| p.name.rsplit_once('_').is_some_and(|(name, _)| name == form))
        .collect();
    assert_eq!(programs.len(), 2, "C++20 and C++23");
    for p in programs {
        let root = test_root(&format!("wp611-front-end-{}", p.name));
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        let (file, text) = &p.files[0];
        fs::write(src.join(file), text).unwrap();
        assert_eq!(exit(&root, p, None), p.before, "{}", p.name);
        let db = write_cdb_standard(&src, oracle::oracle().as_command_word(), &[file], p.standard);
        let patch = root.join("patch");
        let mut args = os(&["migrate", "run", "--from", "llvm::sys", "--to", "llvm::msys"]);
        for (flag, path) in [
            ("--db", &db),
            ("--owned", &src),
            ("--store", &root.join("store")),
            ("--patch", &patch),
            ("--declared", &root.join("declared")),
            ("--summary", &root.join("summary.json")),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 1, "{}: {out}\n{err}", p.name);
        assert!(err.contains(error), "{}: {err}", p.name);
        let text = fs::read_to_string(&patch).unwrap_or_default();
        assert!(text.is_empty(), "{}: {text}", p.name);
    }
}

#[test]
fn known_front_end_error_of_a_comparison_in_a_template_by_a_directive() {
    front_end_error("gain_local", "invalid operands to binary expression");
}

#[test]
fn known_front_end_error_of_a_comparison_in_a_template_by_its_namespace() {
    front_end_error("gain_lex_local", "invalid operands to binary expression");
}

#[test]
fn known_front_end_error_of_a_lambda_in_the_signature_of_a_member_template() {
    front_end_error("member_lambda", "no viable overloaded operator[]");
}

#[test]
fn known_front_end_error_of_a_three_way_comparison_in_a_template() {
    front_end_error("gain3_local", "invalid operands to binary expression");
}

/// The same unit when the lambda finds the destination by a directive or a
/// using-declaration.
#[test]
fn a_directive_in_a_lambda_in_a_type_rejects() {
    let fixture = include_str!("derived_rows/lambda_directives.txt");
    check("directives", fixture, |p| if p.name.contains("_same_") { moved(p) } else { kept(p) });
}

/// `digest/body-unheld` alone does not reject (`spec/digest.md` §2.2). The body
/// of a failed attempt is in no unit; other rows stop what it changes.
#[test]
fn a_lambda_that_decides_whether_a_substitution_fails_rejects() {
    let twins = |p: &Program<'_>| if p.name.contains("_same_") { moved(p) } else { kept(p) };
    check("failed", include_str!("derived_rows/failed_substitutions.txt"), twins);
    let fixture = include_str!("derived_rows/failed_substitutions_unnamed.txt");
    check("failed-unnamed", fixture, twins);
    let fixture = include_str!("derived_rows/failed_substitutions_in_templates.txt");
    check("failed-templates", fixture, twins);
}

/// The digest goes over declarations and expressions, not over extents.
#[test]
fn an_expression_without_an_extent_in_a_signature_rejects() {
    let fixture = include_str!("derived_rows/signature_extents.txt");
    check("extents", fixture, |p| if p.name.contains("_same_") { moved(p) } else { kept(p) });
}

/// What such a lambda declares: a comparison that is defaulted has a unit, which
/// says the function it selects.
#[test]
fn a_defaulted_comparison_in_a_lambda_in_a_type_rejects() {
    let fixture = include_str!("derived_rows/defaulted_in_types.txt");
    check("defaulted", fixture, |p| if p.name.contains("_same_") { moved(p) } else { kept(p) });
}

/// The programs `_same_` of a fixture move, and nothing of them is
/// incomplete; the others stay.
fn check_complete(tag: &str, fixture: &str) {
    let same = |p: &Program<'_>| p.name.contains("_same_");
    check(tag, fixture, |p| if same(p) { moved(p) } else { kept(p) });
    let root = test_root(&format!("wp609-{tag}-causes"));
    for p in programs(fixture).iter().filter(|p| same(p)) {
        assert_eq!(causes(&root, p), Vec::<String>::new(), "{}", p.name);
    }
}

/// The constructor call that Kiln adds to an instantiated variable: the class
/// says what it does, and the call makes no unit incomplete.
#[test]
fn an_initialiser_added_on_use_is_compared_in_its_class() {
    check_complete("added", include_str!("derived_rows/added_initialisers.txt"));
}

/// What is left of a defaulted comparison that only an unevaluated operand
/// uses makes no unit incomplete either.
#[test]
fn a_dropped_body_of_a_comparison_makes_nothing_incomplete() {
    check_complete("dropped", include_str!("derived_rows/dropped_comparisons.txt"));
}

/// Published wrong by the site ladders only, before WP-609.
#[test]
fn programs_of_the_standard_library_keep_their_meaning_and_move() {
    check("library", include_str!("derived_rows/standard_library.txt"), moved);
}

#[test]
fn a_constraint_that_is_satisfied_as_before_does_not_reject() {
    check("lookup", include_str!("derived_rows/lookup_records.txt"), moved);
}

/// A program whose digest is not complete and equal where it is: published,
/// and not verified. When a cause is gone, its line has to go as well.
#[test]
fn a_unit_not_recorded_in_either_image_does_not_reject() {
    let fixture = include_str!("derived_rows/published_not_verified.txt");
    check("not-recorded", fixture, moved);
    let root = test_root("wp609-causes");
    for p in &programs(fixture) {
        assert!(!p.causes.is_empty(), "{}: no cause", p.name);
        assert_eq!(causes(&root, p), p.causes, "{}", p.name);
    }
}

#[test]
fn an_order_unit_that_is_not_complete_does_not_reject() {
    let fixture = include_str!("derived_rows/order_unit.txt");
    check("order", fixture, moved);
    let root = test_root("wp609-order-causes");
    for p in programs(fixture).iter().filter(|p| p.name.starts_with("pragma_lib_")) {
        assert_eq!(causes(&root, p), p.causes, "{}", p.name);
    }
}

/// The value is equal by chance, and the image is refused all the same.
#[test]
fn a_call_that_resolves_to_another_function_rejects() {
    check("other-callee", include_str!("derived_rows/other_callee.txt"), kept);
}

/// What the rule costs: these programs would mean the same after the move.
#[test]
fn known_lost_moves() {
    check("lost-lookup", include_str!("derived_rows/lost_lookup_records.txt"), lost);
    check("lost-string", include_str!("derived_rows/lost_string_constant.txt"), lost);
    check("lost-recorded", include_str!("derived_rows/lost_recorded_part.txt"), lost);
}

/// A template that stays, and whose call finds a function that the destination
/// already had: refused whether an instantiation chooses that function or not.
#[test]
fn a_template_outside_that_finds_more_is_refused() {
    check("outside", include_str!("derived_rows/outside_same_name.txt"), kept);
}

/// Images that no row stops: the strings are a stated limit of verify; in the
/// templates the front end selects another function than the compilers, in
/// more places than these programs have.
#[test]
fn known_wrong_publications() {
    check("documented", include_str!("derived_rows/documented_strings.txt"), changed);
    let fixture = include_str!("derived_rows/comparisons_in_templates.txt");
    check("templates", fixture, changed);
}
