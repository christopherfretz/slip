//! `scripts/census-objects.py`: what it reads from an object, and that its
//! numbers add up and hold no name. No compiler runs here.
//!
//! `census_objects/<case>.txt` is what `nm` printed for the object of
//! `<case>.cpp`, made by g++ 13.3 on `x86_64` with `-std=c++17 -O2 -c`, and
//! `slim_lto.cpp` with `-flto` too. Its `slim_lto.txt` is of an `nm` without the
//! plugin of GCC, `slim_lto_plugin.txt` of `gcc-nm-13`.

#[path = "../../../tests/common/oracle.rs"]
#[allow(dead_code, reason = "this test uses only the refusal")]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/census-objects.py")
}

fn recorded() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/census_objects")
}

/// Classifies each recorded text with the recorded names, and prints a line for it.
const CLASSIFY: &str = r#"
import runpy, sys
script = runpy.run_path(sys.argv[1])
for case in sys.argv[3:]:
    with open("%s/%s.txt" % (sys.argv[2], case)) as f:
        _, mangled, plain = f.read().split("$ ")
    mangled, plain = (t.split("\n", 1)[1] for t in (mangled, plain))
    names = {}
    for m, p in zip(mangled.splitlines(), plain.splitlines()):
        name = m.split(" ", 2)[2]
        names[script["variable"](name)] = p.split(" ", 2)[2].replace("guard variable for ", "")
    o = script["classify"](mangled, names)
    print(case, o if o == "slim" else "tg=%d og=%d internal=%d initfn=%d plugin=%d" % o[:5])
"#;

#[test]
fn an_object_is_classified_by_its_guards_and_private_symbols() {
    let of = |tg: u8, og: u8, internal: u8, initfn: u8| {
        format!("tg={tg} og={og} internal={internal} initfn={initfn} plugin=0")
    };
    let cases = [
        ("dynamic_member", of(1, 0, 0, 1)),
        ("constant_member", of(0, 0, 0, 0)),
        ("constant_with_destructor", of(1, 0, 0, 1)),
        ("ordinary_inline", of(0, 2, 0, 1)),
        ("thread_local_member", of(1, 0, 0, 1)),
        ("used_crtp", of(1, 0, 0, 1)),
        ("variable_template", of(1, 0, 0, 1)),
        // Private to the file: no guard, and no word whether they start.
        ("unnamed_namespace", of(0, 0, 1, 1)),
        ("const_variable_template", of(0, 0, 1, 1)),
        ("local_type_argument", of(0, 0, 1, 1)),
        ("explicit_instantiation", of(1, 0, 0, 1)),
        // An ordinary definition, and a variable of a function.
        ("explicit_specialization", of(0, 0, 0, 1)),
        ("function_static", of(0, 0, 0, 0)),
        ("slim_lto", "slim".to_owned()),
        ("slim_lto_plugin", "tg=1 og=0 internal=0 initfn=0 plugin=1".to_owned()),
    ];
    let mut cmd = proc::tool("python3");
    cmd.args(["-I", "-B", "-c", CLASSIFY]).arg(script()).arg(recorded());
    let out = cmd.args(cases.iter().map(|c| c.0)).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let expected = cases.iter().fold(String::new(), |mut s, (case, answer)| {
        let _ = writeln!(s, "{case} {answer}");
        s
    });
    assert_eq!(String::from_utf8(out.stdout).unwrap(), expected);
}

/// An `nm` that prints the file, whose text is that of a real `nm`. It fails for
/// one that says so.
const NM: &str = "python3 -I -c 'import sys; t = open(sys.argv[2]).read(); \
                  sys.exit(1) if t == \"broken\" else sys.stdout.write(t)'";

struct Build {
    dir: scratch::Scratch,
}

impl Build {
    fn new() -> Build {
        let dir = scratch::Scratch::in_test_root_or_temp("slip-census-objects").unwrap();
        fs::create_dir_all(dir.join("build/sub")).unwrap();
        Build { dir }
    }

    /// Writes what `nm` prints for the recorded case, `more` lines after it.
    fn object(&self, path: &str, case: &str, more: &str) {
        let text = fs::read_to_string(recorded().join(format!("{case}.txt"))).unwrap();
        let listed = text.split("$ ").nth(1).unwrap().split_once('\n').unwrap().1;
        fs::write(self.dir.join(path), format!("{listed}{more}")).unwrap();
    }

    fn run(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let mut cmd = proc::tool("python3");
        cmd.args(["-I", "-B"]).arg(script()).args(args);
        let out = cmd.env("NM", NM).current_dir(self.dir.join("")).output().unwrap();
        let [stdout, stderr] = [out.stdout, out.stderr].map(|t| String::from_utf8(t).unwrap());
        for name in ["slip-census", "build", "secret", "X<", "Reg", "_Z"] {
            assert!(!stdout.contains(name) && !stderr.contains(name), "{stdout}{stderr}");
        }
        (out.status.code(), stdout, stderr)
    }
}

const ORDINARY_GUARD: &str = "0000000000000000 u _ZGV1a\n";

#[test]
fn every_entry_of_a_database_is_in_the_numbers() {
    let build = Build::new();
    build.object("build/sub/one.o", "dynamic_member", "");
    build.object("build/sub/two words.o", "dynamic_member", ORDINARY_GUARD);
    build.object("build/three.o", "unnamed_namespace", "");
    build.object("build/four.o", "constant_member", "");
    build.object("build/slim.o", "slim_lto", "");
    // Two ordinary variables start in it, and none of a template.
    build.object("build/ordinary.o", "ordinary_inline", "");
    fs::write(build.dir.join("build/none.o"), "").unwrap();
    fs::write(build.dir.join("build/secret.o"), "broken").unwrap();
    let dir = build.dir.join("build").display().to_string();
    let entries = [
        // `output` is against the top of the build here, as CMake writes it.
        format!(
            r#"{{"directory":"{dir}/sub","command":"g++ -c a.cpp -o one.o","output":"sub/one.o"}}"#
        ),
        format!(r#"{{"directory":"{dir}/sub","command":"g++ -c a.cpp '-otwo words.o'"}}"#),
        format!(r#"{{"directory":"{dir}","arguments":["g++","-othree.o","-c","a.cpp"]}}"#),
        r#"{"directory":".","arguments":["g++","-c","a.cpp"],"output":"four.o"}"#.to_owned(),
        r#"{"directory":"sub/..","arguments":["g++","-c","a.cpp","-o","slim.o"]}"#.to_owned(),
        format!(r#"{{"directory":"{dir}","arguments":["g++","--output=none.o","a.cpp"]}}"#),
        format!(r#"{{"directory":"{dir}","command":"g++ -c a.cpp -o secret.o"}}"#),
        format!(r#"{{"directory":"{dir}","command":"g++ -c a.cpp -o gone.o"}}"#),
        format!(r#"{{"directory":"{dir}","command":"g++ -c a.cpp -o ordinary.o"}}"#),
        format!(r#"{{"directory":"{dir}","command":"g++ -c a.cpp -o sub/../four.o"}}"#),
        format!(r#"{{"directory":"{dir}","command":"g++ -c a.cpp"}}"#),
        format!(r#"{{"directory":"{dir}","command":"g++ 'a.cpp -o a.o"}}"#),
        r#"{"command":"g++ -c a.cpp -o a.o"}"#.to_owned(),
        r#""secret""#.to_owned(),
    ];
    fs::write(build.dir.join("build/db.json"), format!("[{}]", entries.join(","))).unwrap();
    let expected = "\
Object files that start a variable of a template. Numbers only, no names.

       14  entries of the database (the next three lines + objects)
        3  not understood
        1  without an output
        1  with the object of an entry before
        2    of all have a relative directory, taken from the database's own
        9  objects (missing + not readable + read)
        1  missing
        1  not readable: only LTO code, run again with NM=gcc-nm
        1  not readable: nm reports an error
        6  read
        1    of these have no symbol at all
        0    of these listed by an LTO plugin

Of the objects that were read:
        1  low: a variable of a template starts, and one other with a guard (16.7 %)
        2  mid: a variable of a template starts (33.3 %)
        3  wide: mid, or one that is private to the file may start (50.0 %)
";
    for jobs in ["1", "3"] {
        let (code, out, err) = build.run(&["--objects-from", "build/db.json", "-j", jobs]);
        assert_eq!((code, out.as_str()), (Some(0), expected), "{err}");
        assert_eq!(err, "9 of 9 objects\n");
    }
    // Asked for the census too, whose directory has no line per unit.
    let (code, out, _) = build.run(&["--objects-from", "build/db.json", "--census", "build"]);
    let not_joined = "\nNot joined: the directory of --census has no `starts.jsonl`.\n";
    assert_eq!((code, out), (Some(0), format!("{expected}{not_joined}")));
}

#[test]
fn the_census_and_the_objects_are_joined_unit_by_unit() {
    let build = Build::new();
    let dir = build.dir.join("build").display().to_string();
    let mut starts = String::new();
    let mut unit = |object: &str, counts: [u8; 4], reason: &str| {
        let [ir, iu, or, ou] = counts;
        let _ = writeln!(
            starts,
            r#"{{"file":"/secret.cpp","object":{object},"inst_runs":{ir},"inst_undeclared":{iu},"other_runs":{or},"other_undeclared":{ou},"reason":{reason}}}"#
        );
    };
    let any = r#""any_case""#;
    let constants = r#""constants""#;
    for (name, case, more, counts, reason) in [
        // Both say yes: with nothing else, with an ordinary start, with a guard.
        ("a", "dynamic_member", "", [1, 0, 0, 0], "null"),
        ("b", "dynamic_member", "", [1, 0, 1, 0], any),
        ("c", "dynamic_member", ORDINARY_GUARD, [1, 0, 0, 1], constants),
        // Only the census; the object only; the constant; neither.
        ("d", "constant_member", "", [2, 0, 0, 0], any),
        ("e", "dynamic_member", "", [0, 0, 1, 0], "null"),
        ("e2", "dynamic_member", "", [0, 0, 1, 0], "null"),
        ("f", "dynamic_member", "", [0, 1, 0, 1], constants),
        ("g", "constant_member", "", [0, 1, 1, 0], constants),
        ("h", "unnamed_namespace", "", [0, 0, 0, 0], "null"),
        ("i", "slim_lto", "", [0, 0, 0, 0], "null"),
    ] {
        build.object(&format!("build/{name}.o"), case, more);
        unit(&format!(r#""{dir}/{name}.o""#), counts, reason);
    }
    unit(&format!(r#""{dir}/gone.o""#), [1, 0, 1, 0], any);
    unit(&format!(r#""{dir}/sub/../a.o""#), [1, 0, 1, 0], any);
    unit("null", [1, 0, 1, 0], any);
    starts.push_str("{\"file\":\"/secret.cpp\"}\n");
    fs::write(build.dir.join("build/starts.jsonl"), starts).unwrap();
    let (code, out, err) = build.run(&["--census", "build"]);
    let joined = "
Joined with the census:
       14  units that the census read (the next four lines + both read)
        1  lines of `starts.jsonl` that are not understood
        1  without an object
        1  with the object of a unit before
        2  with an object that is missing or not readable
        9  both read

A variable of a template starts, of the units both read:
        3  census yes, object yes (33.3 %)
        1  census yes, object no (11.1 %)
        1  census only as an undeclared constant, object yes (11.1 %)
        2  census no, object yes (22.2 %)
        2  object no, and the census has none or only undeclared constants (22.2 %)

The answer of the census, and in how many of these units the object says mid:
        2  refused, any_case                    1
        3  refused, constants                   2
        0  refused, ordinary_constants          0
        4  not refused                          3

        4  confirmed: mid, and something else starts (44.4 %)
";
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains("\n       11  objects (missing + not readable + read)\n"), "{out}");
    assert!(out.ends_with(joined), "{out}");
}

/// One word is in every place that the script reads: paths, names of symbols, the
/// commands, the fields, the arguments, the programs and what these print as an error.
#[test]
fn no_text_of_the_user_is_in_an_output() {
    let build = Build::new();
    let word = "Zyzzyva";
    let dir = build.dir.join(word);
    fs::create_dir(&dir).unwrap();
    let guard = |name: &str| format!("0000000000000000 u {name}\n");
    let (made, private) = ("_ZGVN7ZyzzyvaIiE1mE", "0000000000000000 b _ZN7ZyzzyvaIiE1kE\n");
    build.object(
        "Zyzzyva/Zyzzyva.o",
        "dynamic_member",
        &(guard(made) + &guard("_ZGV7Zyzzyva") + private),
    );
    fs::write(dir.join("broken.o"), "broken").unwrap();
    let at = dir.display();
    let entries = [
        format!(
            r#"{{"directory":"{at}","file":"{word}.cpp","command":"{word} -D{word} -o {word}.o"}}"#
        ),
        format!(r#"{{"directory":"{at}","arguments":["{word}"],"output":"broken.o"}}"#),
        format!(r#"{{"directory":"{at}","arguments":["{word}"],"output":"{word}-gone.o"}}"#),
        format!(r#"{{"directory":"{at}","command":"'{word}"}}"#),
        format!(r#"{{"{word}":"{word}"}}"#),
        format!(r#""{word}""#),
    ];
    fs::write(dir.join("db.json"), format!("[{}]", entries.join(","))).unwrap();
    let row = |object: &str, reason: &str| {
        format!(
            r#"{{"file":"{at}/{word}.cpp","object":"{at}/{object}","inst_runs":1,"inst_undeclared":0,"other_runs":1,"other_undeclared":0,"reason":"{reason}"}}"#
        )
    };
    let rows =
        [row(&format!("{word}.o"), "any_case"), row("broken.o", "any_case"), row("x.o", word)];
    fs::write(dir.join("starts.jsonl"), rows.join("\n") + "\n").unwrap();
    fs::write(dir.join("bad.json"), word).unwrap();
    // It says on the standard error what it read, and fails.
    let loud = format!("python3 -I -c 'import sys; sys.exit(\"{word}\" + sys.argv[2])'");
    let missing = format!("/{word}/{word}-nm");
    let quote = format!("'{word}");
    let (db, bad, census) = ("Zyzzyva/db.json", "Zyzzyva/bad.json", "Zyzzyva");
    let both = ["--objects-from", db, "--census", census];
    for (nm, args, code, message) in [
        (NM, &both[..], 0, ""),
        (&loud, &both, 0, ""),
        (&missing, &both, 2, "the nm program cannot be run (FileNotFoundError)"),
        // An error that the script does not expect: only its type and a line.
        (&quote, &both, 2, "ValueError in line "),
        (NM, &["--objects-from", bad], 2, "the database cannot be read (JSONDecodeError)"),
        (NM, &["--objects-from", census], 2, "the database cannot be read (IsADirectoryError)"),
        (NM, &["--census", "Zyzzyva/none"], 2, "the directory of --census has no `starts.jsonl`"),
        (NM, &["--Zyzzyva"], 2, "the arguments are not understood, see --help"),
        (
            NM,
            &["--objects-from", db, "-j", word],
            2,
            "the arguments are not understood, see --help",
        ),
    ] {
        let mut cmd = proc::tool("python3");
        cmd.args(["-I", "-B"]).arg(script()).args(args);
        let out = cmd.env("NM", nm).current_dir(build.dir.join("")).output().unwrap();
        let [stdout, stderr] = [out.stdout, out.stderr].map(|t| String::from_utf8(t).unwrap());
        assert_eq!(out.status.code(), Some(code), "{nm} {args:?}\n{stdout}{stderr}");
        assert!(!stdout.contains(word) && !stderr.contains(word), "{args:?}\n{stdout}{stderr}");
        assert!(stderr.contains(message), "{args:?}\n{stderr}");
        if code == 0 {
            assert!(stdout.contains("        3  not understood\n"), "{stdout}");
        }
        if (nm, code) == (NM, 0) {
            for line in ["1  not readable: nm reports", "1  low:", "1  lines of", "1  both read\n"]
            {
                assert!(stdout.contains(&format!("        {line}")), "{line}\n{stdout}");
            }
        }
    }
}

#[test]
fn an_error_has_no_path() {
    let build = Build::new();
    fs::write(build.dir.join("build/secret.json"), "{").unwrap();
    fs::write(build.dir.join("build/object.json"), "{}").unwrap();
    for (args, message) in [
        (&["--objects-from", "secret.json"][..], "the database cannot be read (FileNotFoundError)"),
        (&["--objects-from", "build/secret.json"], "the database cannot be read (JSONDecodeError)"),
        (&["--objects-from", "build/object.json"], "the database is not a list of entries"),
        (&["--census", "secret"], "the directory of --census has no `starts.jsonl`"),
        (&["/secret"], "the arguments are not understood, see --help"),
        (&["--objects-from", "secret", "-j", "0"], "-j needs a number from 1 on"),
        (&[], "give --objects-from, --census or both, see --help"),
    ] {
        let (code, out, err) = build.run(args);
        assert_eq!((code, err), (Some(2), format!("census-objects: {message}\n")), "{out}");
    }
}
