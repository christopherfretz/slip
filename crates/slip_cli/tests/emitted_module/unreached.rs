//! What the commands that an image does not reach say of a pair by order
//! (`spec/landed/migrate/WP-862.md` §2, rule 2). The images are written by
//! hand and the front end names nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use slip_exec::jobserver::Pool;
use slip_exec::process::Limits;
use slip_model::Observer;

use crate::emitted::tests::{command, observer, scratch, write};
use crate::emitted::{Answer, Compilers, Judge, Outside, Reader, Rule};
use crate::{rows, why};

const COMPILERS: [[&str; 2]; 2] = [["g++", "gcc"], ["clang++-19", "clang-19"]];
const KEEPS: &str = "another command keeps it or has its new name in the source";
const SILENT: &str = "nothing says whether another command keeps it";

/// `own1` calls `f` of `space`, which the file has.
fn calls(space: &str) -> String {
    format!(
        "namespace {space} {{ inline int f() {{ return 7; }} }}\nint own1() {{ return {space}::f(); }}\n"
    )
}

/// The judge of the commands `observers` and `outside`.
fn judge(dir: &Path, observers: &[Observer], outside: &[Outside], options: &Compilers) -> Judge {
    let (pool, limits) = (Pool::none(), Limits::default());
    let readers = (observers, outside);
    Judge::with(dir.join("run"), readers, options, pool, limits, 0, &mut |_| {}).unwrap()
}

/// What it says of the image that changes the first file of `readers`, or also
/// others. A reader without files is one that the front end does not say.
fn ask(
    judge: &Judge,
    dir: &Path,
    readers: &[(&Observer, Option<&PathBuf>)],
    changed: &[(&PathBuf, String)],
) -> (Vec<Option<Answer>>, u64) {
    let changed: BTreeMap<PathBuf, Vec<u8>> =
        changed.iter().map(|(path, text)| ((*path).clone(), text.clone().into_bytes())).collect();
    let readers: Vec<_> = readers
        .iter()
        .map(|(observer, file)| Reader { observer, inputs: file.map(|f| [f.clone()].into()) })
        .collect();
    let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
    let (said, by_order) = judge.compare(&readers, &changed, &near, &|_| Ok(rows(&[]))).unwrap();
    let said = readers.iter().map(|reader| said.get(&reader.observer.id).cloned()).collect();
    (said, by_order.refused.get(&Rule::Elsewhere).copied().unwrap_or(0))
}

/// A command that no edit reaches holds the pair by a symbol that it has,
/// whatever its language, and lets it be by any other. It is compiled once for
/// all images of the run.
#[test]
fn wp862_a_command_that_no_edit_reaches_is_asked_for_its_symbols() {
    let spelled = |symbol: &str| format!("int spelled __asm__(\"{symbol}\") = 1;\n");
    let assembled =
        |symbol: &str| format!("#define NAME {symbol}\n.data\n.globl NAME\nNAME: .long 1\n");
    let (old, new) = ("_ZN3old1fEv", "_ZN5other1fEv");
    let cases = [
        ("b.cpp", calls("old").replace("own1", "own2"), true),
        ("b.cpp", calls("other").replace("own1", "own2"), true),
        ("b.cpp", calls("third").replace("own1", "own2"), false),
        ("b.c", spelled(old), true),
        ("b.c", spelled(new), true),
        ("b.c", "int spelled = 1;\n".to_owned(), false),
        ("b.S", assembled(old), true),
        ("b.S", assembled(new), true),
        ("b.S", assembled("spelled"), false),
    ];
    for [cxx, cc] in COMPILERS {
        for (n, (name, text, holds)) in cases.iter().enumerate() {
            let dir = scratch(&format!("unreached-{cxx}-{n}"));
            let main = write(&dir, "a.cpp", &calls("old"));
            let other = write(&dir, name, text);
            let taken = name.ends_with("cpp");
            let mut observers = vec![observer(1, &dir, &[cxx, "-O0", "a.cpp"])];
            let mut outside = Vec::new();
            if taken {
                observers.push(observer(2, &dir, &[cxx, "-O0", name]));
            } else {
                let command = Ok(command(&dir, &[cc, "-c", name]));
                outside.push(Outside { main: other.to_str().unwrap().into(), command });
            }
            let judge = judge(&dir, &observers, &outside, &Compilers::default());
            let files = [&main, &other];
            let readers: Vec<_> = observers.iter().zip(files.map(Some)).collect();
            for more in ["", "// another image\n"] {
                let image = [(&main, calls("other") + more)];
                let (said, refused) = ask(&judge, &dir, &readers, &image);
                let at = format!("{cxx} {name} {text}: {said:?}");
                if *holds {
                    assert!(why(said[0].as_ref().unwrap()).ends_with(KEEPS), "{at}");
                } else {
                    assert!(matches!(said[0], Some(Answer::Same(_))), "{at}");
                }
                assert_eq!(refused, u64::from(*holds), "{at}");
                assert!(said.get(1).is_none_or(Option::is_none), "{at}");
                let rest = judge.rest();
                assert_eq!((rest.compiled, rest.silent.len()), (1, 0), "{at}");
            }
        }
    }
}

/// What a command emits for one image does not count for another one: the
/// second file makes the same change in one image and is not reached in the
/// next.
#[test]
fn wp862_a_command_is_seen_as_each_image_leaves_it() {
    for [cxx, _] in COMPILERS {
        for reached in [[true, false, true], [false, true, false]] {
            let dir = scratch(&format!("reached-{cxx}-{}", reached[0]));
            let second = |space| calls(space).replace("own1", "own2");
            let files = [write(&dir, "a.cpp", &calls("old")), write(&dir, "b.cpp", &second("old"))];
            let observers = [(1, "a.cpp"), (2, "b.cpp")]
                .map(|(n, name)| observer(n, &dir, &[cxx, "-O0", name]));
            let judge = judge(&dir, &observers, &[], &Compilers::default());
            let readers: Vec<_> = observers.iter().zip(files.iter().map(Some)).collect();
            for (n, both) in reached.into_iter().enumerate() {
                let end = format!("// image {n}\n");
                let mut image = vec![(&files[0], calls("other") + &end)];
                image.extend(both.then(|| (&files[1], second("other") + &end)));
                let (said, _) = ask(&judge, &dir, &readers, &image);
                let same = matches!(said[0], Some(Answer::Same(_)));
                assert_eq!(same, both, "{cxx} {reached:?} {n}: {said:?}");
                // Its source is compiled at most once for this.
                assert_eq!(judge.rest().compiled, u64::from(!reached[0]), "{cxx} {reached:?} {n}");
            }
        }
    }
}

/// A command without a text could have any symbol. The refusal names it. A
/// pair by a row, and an image without a pair by order, are not held.
#[test]
fn wp862_a_command_without_a_text_holds_every_pair_by_order() {
    let missing = "/nowhere/bin/c++";
    let options =
        Compilers { not_compiled: [missing.as_bytes().to_vec()].into(), ..Compilers::default() };
    // The command of the second file, whether the front end takes it, whether
    // it says which files it reads, and why there is no text.
    let forms = [
        ("broken.cpp", None, true, true, "does not compile"),
        ("b.cpp", Some(missing), true, true, "its compiler is not on this machine"),
        ("b.cpp", None, true, false, "the front end does not say which files it read"),
        ("b.c", Some(missing), false, true, "its compiler is not on this machine"),
        ("b.c", Some(""), false, true, "no command"),
    ];
    for [cxx, _] in COMPILERS {
        for (n, (name, compiler, taken, says, reason)) in forms.into_iter().enumerate() {
            let dir = scratch(&format!("no-text-{cxx}-{n}"));
            let main = write(&dir, "a.cpp", &calls("old"));
            let text = if name == "broken.cpp" { "int b() { return }\n" } else { "int b();\n" };
            let other = write(&dir, name, text);
            let argv = [compiler.unwrap_or(cxx), "-c", name];
            // The compiler that the options name has to be one of a command.
            let named = observer(3, &dir, &[missing, "a.cpp"]);
            let mut observers = vec![observer(1, &dir, &[cxx, "-O0", "a.cpp"])];
            let mut outside = Vec::new();
            if taken {
                observers.push(observer(2, &dir, &argv));
            } else {
                let command = if argv[0].is_empty() {
                    Err("no command".into())
                } else {
                    Ok(command(&dir, &argv))
                };
                outside.push(Outside { main: other.to_str().unwrap().into(), command });
            }
            let known: Vec<_> = observers.iter().cloned().chain([named]).collect();
            let judge = judge(&dir, &known, &outside, &options);
            let files = [Some(&main), Some(&other).filter(|_| says)];
            let readers: Vec<_> = observers.iter().zip(files).collect();
            let (said, refused) = ask(&judge, &dir, &readers, &[(&main, calls("other"))]);
            let at = format!("{cxx} {n}: {said:?}");
            let Some(Answer::Refused { why, first, together: true, .. }) = &said[0] else {
                panic!("{at}");
            };
            assert!(why.contains(SILENT) && why.contains(reason), "{at}");
            assert_eq!(first.as_deref(), other.to_str(), "{at}");
            assert_eq!(refused, 1, "{at}");
            assert_eq!(judge.rest().silent.len(), 1, "{at}");
            // It is not compiled again for the next image.
            let next = calls("other") + "// changed\n";
            let (_, refused) = ask(&judge, &dir, &readers, &[(&main, next)]);
            assert_eq!(refused, 1, "{at}");
            assert_eq!(judge.rest().compiled, u64::from(name == "broken.cpp"), "{at}");
            // Nothing is asked where no answer rests on a guess.
            let same = calls("old") + "// changed\n";
            let (said, refused) = ask(&judge, &dir, &readers, &[(&main, same)]);
            assert!(matches!(said[0], Some(Answer::Same(_))), "{at}");
            assert_eq!(refused, 0, "{at}");
        }
    }
}

/// §2, a loss: neither compiler gives a text for an assembler file that is not
/// preprocessed. This one has nothing to do with the pair, and the image is
/// right.
#[test]
fn wp862_loss_an_assembler_file_that_is_not_preprocessed_holds_the_pairs() {
    for [cxx, cc] in COMPILERS {
        let dir = scratch(&format!("not-preprocessed-{cxx}"));
        let main = write(&dir, "a.cpp", &calls("old"));
        let other = write(&dir, "b.s", ".data\n.globl apart\napart: .long 1\n");
        let observers = [observer(1, &dir, &[cxx, "-O0", "a.cpp"])];
        let command = Ok(command(&dir, &[cc, "-c", "b.s"]));
        let outside = [Outside { main: other.to_str().unwrap().into(), command }];
        let judge = judge(&dir, &observers, &outside, &Compilers::default());
        let readers = [(&observers[0], Some(&main))];
        let (said, _) = ask(&judge, &dir, &readers, &[(&main, calls("other"))]);
        let Some(Answer::Refused { why, first, .. }) = &said[0] else { panic!("{cxx}: {said:?}") };
        assert!(why.contains(SILENT) && why.contains("wrote no text"), "{cxx}: {why}");
        assert_eq!(first.as_deref(), other.to_str(), "{cxx}");
    }
}
