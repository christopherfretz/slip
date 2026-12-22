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
//! program that does not link. `//stay` lines are its lines of the policy,
//! and `//-- <file>` begins each file of a program that has several.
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
    /// `None` when nothing of the program is published.
    after: Option<Exit>,
    stay: Vec<&'a str>,
    /// By name in the tree: `<program>.cpp`, or `<program>_<file>`.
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
                after: (after != "-").then(|| exit(after)),
                stay: Vec::new(),
                files: Vec::new(),
            });
            continue;
        }
        // Before the first program: what the file is about.
        let Some(program) = out.last_mut() else { continue };
        if line.starts_with("//stay ") {
            program.stay.push(&line[2..]);
        } else if let Some(file) = line.strip_prefix("//-- ") {
            program.files.push((format!("{}_{file}", program.name), String::new()));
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
        if file.ends_with(".cpp") {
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
            if file.ends_with(".cpp") {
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
    for (mode, flags) in
        [("ordinary", &[][..]), ("ladders", &["--site-ladders", "--judge-rounds", "20"][..])]
    {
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
            if exit != p.after {
                wrong.push(format!("{}, {mode}: published {exit:?}, not {:?}", p.name, p.after));
            }
        }
    }
    assert!(wrong.is_empty(), "{tag}: {} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Nothing of the program is published.
fn kept(p: &Program<'_>) -> bool {
    p.after.is_none()
}

/// The program is published and does what it did.
fn moved(p: &Program<'_>) -> bool {
    p.after == Some(p.before)
}

/// The program is published and does something else: a known wrong image.
fn changed(p: &Program<'_>) -> bool {
    p.after.is_some_and(|after| after != p.before)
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
    check("lost-wp616", include_str!("derived_rows/lost_indeterminate.txt"), kept);
}

/// Images that no row on an entity stops. A package that cures one moves its
/// programs to the fixture of what then holds.
#[test]
fn known_wrong_publications() {
    check("wrong-wp611", include_str!("derived_rows/wrong_local_bodies.txt"), changed);
    check("wrong-wp616", include_str!("derived_rows/wrong_indeterminate.txt"), changed);
    check("wrong", include_str!("derived_rows/wrong_known.txt"), changed);
}
