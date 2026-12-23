//! Derived rows at the publication gate (`docs/wp/WP-609.md`,
//! `spec/migrate.md` §8, `spec/verify.md` §4 step 3 "Lookup records").
//!
//! A row the move changes on an entity, or that one image alone has,
//! rejects its reader; a changed lookup record alone does not. The proof is
//! the program: each one is compiled and run before the move and, when the
//! run publishes a change of it, after.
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

/// The program is published and does what it did.
fn moved(p: &Program<'_>) -> bool {
    p.after == [Some(p.before); 2]
}

/// What is published of the program does something else: a known wrong image.
fn changed(p: &Program<'_>) -> bool {
    !kept(p) && p.after.iter().flatten().all(|after| *after != p.before)
}

#[test]
fn a_row_on_an_entity_rejects() {
    check("entity", include_str!("derived_rows/entity.txt"), kept);
}

#[test]
fn an_emitted_entity_of_one_image_rejects() {
    check("one-image", include_str!("derived_rows/one_image.txt"), kept);
}

#[test]
fn an_indeterminate_entity_rejects() {
    check("indeterminate", include_str!("derived_rows/indeterminate.txt"), kept);
}

#[test]
fn changed_lookup_records_alone_do_not_reject() {
    check("lookup", include_str!("derived_rows/lookup_records.txt"), moved);
}

/// Published wrong by the site ladders only, before WP-609.
#[test]
fn programs_of_the_standard_library_keep_their_meaning_and_move() {
    check("library", include_str!("derived_rows/standard_library.txt"), moved);
}

/// What the rule costs: these programs would mean the same after the move.
#[test]
fn known_lost_moves() {
    check("lost", include_str!("derived_rows/lost_moves.txt"), kept);
}

/// The part of that cost that WP-616 is to give back. When a cause is gone, its
/// programs move: they then belong to `lookup_records.txt`.
#[test]
fn known_lost_moves_of_uncovered_entities() {
    let fixture = include_str!("derived_rows/lost_indeterminate.txt");
    check("lost-wp616", fixture, kept);
    let root = test_root("wp609-causes");
    let programs = programs(fixture);
    for p in programs.iter().filter(|p| !p.name.starts_with("control_")) {
        assert!(!p.causes.is_empty(), "{}: no cause", p.name);
        let causes = causes(&root, p);
        println!("{}: {}: WP-616", p.name, causes.join(", "));
        assert_eq!(causes, p.causes, "{}: WP-616 cures these", p.name);
    }
}

/// Programs that would mean the same, lost to a row on the order unit. WP-627
/// gives back those with a skipped group.
#[test]
fn known_lost_moves_by_the_order_unit() {
    let fixture = include_str!("derived_rows/lost_order.txt");
    check("lost-order", fixture, kept);
    let root = test_root("wp609-order-causes");
    for p in programs(fixture).iter().filter(|p| p.name.starts_with("pragma_lib_")) {
        assert_eq!(causes(&root, p), p.causes, "{}", p.name);
    }
}

/// Images that no row on an entity stops. A package that cures one moves its
/// programs to the fixture of what then holds.
#[test]
fn known_wrong_publications() {
    check("wrong-wp611", include_str!("derived_rows/wrong_local_bodies.txt"), changed);
    check("wrong-wp616", include_str!("derived_rows/wrong_indeterminate.txt"), changed);
    check("wrong", include_str!("derived_rows/wrong_known.txt"), changed);
}

/// What the rule spares and should not: the changed `<operands>` row of a
/// lambda in an unevaluated operand. WP-611 stops these six programs; their
/// twins, which mean the same, still move.
#[test]
fn known_wrong_publications_of_unevaluated_lambdas() {
    let fixture = include_str!("derived_rows/wrong_unevaluated_lambdas.txt");
    check(
        "wrong-lambda",
        fixture,
        |p| {
            if p.name.contains("_same_") { moved(p) } else { changed(p) }
        },
    );
}
