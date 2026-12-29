//! The images with a space in each printed macro argument
//! (`spec/landed/migrate/WP-713.md` §4), with gaps and accepted texts written by
//! hand: a run of the command has no reader for some of them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use slip_exec::jobserver::Pool;
use slip_exec::process::Limits;
use slip_model::relaxed::{Gap, text_digest};
use slip_model::{Digest, Observer};

use crate::emitted::tests::{observer, scratch, script, write};
use crate::emitted::{Answer, Compilers, Judge, Reader};
use crate::{rows, why};

const COMPILERS: [&str; 2] = ["g++", "clang++-19"];
/// Stands for a gap in the texts below.
const GAP: char = '¦';

/// A file of the source and of the image. The gaps of both are marked and pair up
/// in their order.
type File<'a> = (&'a str, &'a str, &'a str);

/// A reader: its main file, and the files whose gaps verify accepted for it.
type Of<'a> = (&'a str, &'a [&'a str]);

/// The offsets of the marked gaps, and the text without the marks.
fn gaps(text: &str) -> (Vec<u64>, String) {
    let parts: Vec<&str> = text.split(GAP).collect();
    let ends = parts.iter().scan(0, |at, part| {
        *at += part.len() as u64;
        Some(*at)
    });
    (ends.take(parts.len() - 1).collect(), parts.concat())
}

/// The answers for `readers`, which all read every file, and how many texts the
/// compiler wrote for them. Verify accepted the texts `accepted` for each of them.
fn judged(
    (name, compiler, flags): (&str, &str, &[&str]),
    files: &[File<'_>],
    readers: &[Of<'_>],
    accepted: &[(&str, &str)],
) -> (Vec<Answer>, usize) {
    let dir = scratch(&format!("printed-{name}-{compiler}{}", flags.concat()));
    let mut changed = BTreeMap::new();
    let mut of_file: BTreeMap<&str, BTreeSet<(Gap, Gap)>> = BTreeMap::new();
    let mut inputs: BTreeSet<PathBuf> = BTreeSet::new();
    for (file, before, after) in files {
        let ((a, before), (b, after)) = (gaps(before), gaps(after));
        assert_eq!(a.len(), b.len(), "{file}");
        let path = write(&dir, file, &before);
        let gap = |offset: &u64| Gap { path: path.to_str().unwrap().into(), offset: *offset };
        of_file.insert(file, a.iter().map(gap).zip(b.iter().map(gap)).collect());
        inputs.insert(path.clone());
        if before != after {
            changed.insert(path, after.into_bytes());
        }
    }
    let observers: Vec<Observer> = (1..)
        .zip(readers)
        .map(|(n, (main, _))| {
            observer(n, &dir, &[&[compiler, "-std=c++20"], flags, &[*main]].concat())
        })
        .collect();
    let log = write(&dir, "runs", "");
    let line = format!("case \" $* \" in *' -o '*) echo x >> {};; esac", log.display());
    let counts = script(&dir, "counts", &format!("{line}\nexec {compiler} \"$@\""));
    let options = Compilers {
        named: [(compiler.as_bytes().to_vec(), counts)].into(),
        ..Compilers::default()
    };
    let judge = Judge::new(
        dir.join("run"),
        &observers,
        &options,
        Pool::none(),
        Limits::default(),
        0,
        // It says that the compiler is run by another name.
        &mut |_| (),
    )
    .unwrap();
    let asked: Vec<Reader<'_>> =
        observers.iter().map(|o| Reader { observer: o, inputs: Some(inputs.clone()) }).collect();
    let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
    let known = |observer: &Observer| {
        let mut sides = rows(&[("_ZN6legacy1fEv", "_ZN4acme1fEv")]);
        let digest = |text: &str| text_digest(text.as_bytes());
        sides.texts = accepted.iter().map(|(a, b)| (digest(a), digest(b))).collect();
        let (_, own) = readers[usize::from(observer.id.0[0]) - 1];
        sides.gaps = own.iter().flat_map(|file| of_file[file].clone()).collect();
        Ok(sides)
    };
    let mut said = judge.compare(&asked, &changed, &near, &known).unwrap().0;
    let runs = fs::read_to_string(log).unwrap().lines().count();
    ((1..=readers.len() as u8).map(|n| said.remove(&Digest([n; 32])).unwrap()).collect(), runs)
}

const HEAD: &str = "#define TEXT(x) text(#x, x)\nconst char *text(const char *, int);\n";
const PAIR: [(&str, &str); 1] = [("legacy::f()", "acme::f()")];

fn space(name: &str) -> String {
    format!("{HEAD}namespace {name} {{ int f(); }}\n")
}

fn accepted(answer: &Answer) -> Vec<(String, String)> {
    match answer {
        Answer::Same(same) => {
            same.texts.iter().map(|text| (text.before.clone(), text.after.clone())).collect()
        }
        other => panic!("{other:?}"),
    }
}

/// Each configuration of a test.
fn each(check: impl Fn(&str, &[&str])) {
    for compiler in COMPILERS {
        for level in ["-O0", "-O2"] {
            check(compiler, &[level]);
        }
    }
}

/// §4: a reader is judged with the spaces of the arguments that verify accepted for
/// it. The argument of the header is accepted for the first one only. The second has
/// one of its own beside it, with the same texts.
#[test]
fn wp893_a_space_of_another_reader_explains_nothing() {
    let header = |name: &str| {
        format!("{}inline const char *h() {{ return TEXT({name}{GAP}::f()); }}\n", space(name))
    };
    let main = |name: &str, own: &str| {
        format!(
            "#include \"a.h\"\nconst char *{own}() {{ return TEXT({name}{GAP}::f()); }}\nconst char *use() {{ return h(); }}\n"
        )
    };
    let files = [
        ("a.h", &*header("legacy"), &*header("acme")),
        ("a.cpp", &*main("legacy", "a"), &*main("acme", "a")),
        ("b.cpp", &*main("legacy", "b"), &*main("acme", "b")),
    ];
    let first: Of<'_> = ("a.cpp", &["a.h", "a.cpp"]);
    each(|compiler, flags| {
        let at = ("other-reader", compiler, flags);
        let (said, runs) = judged(at, &files, &[first, ("b.cpp", &["b.cpp"])], &PAIR);
        let pair = PAIR.map(|(a, b)| (a.to_owned(), b.to_owned()));
        assert_eq!((&*accepted(&said[0]), runs), (&pair[..], 8), "{compiler} {flags:?}");
        let why = why(&said[1]);
        assert!(why.ends_with(": it does not come from a printed argument"), "{why}");
        let (said, _) = judged(at, &files, &[first, ("b.cpp", &["a.h", "b.cpp"])], &PAIR);
        assert_eq!(accepted(&said[1]), pair, "{compiler} {flags:?}");
    });
}

/// §4: a reader whose texts verify accepted costs two compiles more than one that is
/// refused for the pair. That these two are not the entries of the cache for the source
/// and the image shows in the answer: with them no text reacts.
#[test]
fn wp893_the_spaces_cost_two_compiles() {
    let main = |name: &str| {
        format!("{}const char *a() {{ return TEXT({name}{GAP}::f()); }}\n", space(name))
    };
    let (source, image) = (main("legacy"), main("acme"));
    let files = [("a.cpp", &*source, &*image)];
    each(|compiler, flags| {
        let one = |accepted: &[(&str, &str)]| {
            judged(("runs", compiler, flags), &files, &[("a.cpp", &["a.cpp"])], accepted)
        };
        let (said, runs) = one(&PAIR);
        assert_eq!((accepted(&said[0]).len(), runs), (1, 4), "{compiler} {flags:?}");
        let (said, runs) = one(&[]);
        assert!(why(&said[0]).ends_with(": no accepted pair"), "{said:?}");
        assert_eq!(runs, 2, "{compiler} {flags:?}");
    });
}

/// §4: a macro that is printed also names a file, and the files with the spaces in
/// their names are there. The literal in each reads like the text that the macro
/// prints there, so all texts react, and only the files tell that this one is none.
#[test]
fn wp893_a_space_that_leads_to_another_file_is_refused() {
    let main = |name: &str| {
        format!(
            "{}#define NAME {name}{GAP}::f()
#define SHOW(x) TEXT(x)
#define FILE_OF(x) #x
#define IN(x) FILE_OF(x)
const char *printed() {{ return SHOW(NAME); }}
const char *literal() {{ return
#include IN(NAME)
; }}
",
            space(name)
        )
    };
    let texts = ["legacy::f()", "legacy ::f()", "acme::f()", "acme ::f()"];
    let literals = texts.map(|text| format!("\"{text}\"\n"));
    let (source, image) = (main("legacy"), main("acme"));
    let mut files = vec![("a.cpp", &*source, &*image)];
    files.extend(texts.iter().zip(&literals).map(|(name, text)| (*name, &**text, &**text)));
    each(|compiler, flags| {
        let reader: [Of<'_>; 1] = [("a.cpp", &["a.cpp"])];
        // The files with a space in their names are not there.
        let without = [files[0], files[1], files[3]];
        let (said, _) = judged(("no-file", compiler, flags), &without, &reader, &PAIR);
        let none = why(&said[0]);
        assert!(none.contains("with it the source does not compile"), "{none}");
        assert!(none.ends_with(": the space changes more than texts"), "{none}");
        let (said, _) = judged(("file", compiler, flags), &files, &reader, &PAIR);
        let why = why(&said[0]);
        assert!(why.contains("with it the source is made of other files"), "{why}");
        assert!(why.ends_with(": the space changes more than texts"), "{why}");
    });
}

/// §4: two equal definitions of a macro of which only the one that is printed gets
/// the space. The compilers take the later one then, and say nothing with the `-w` of the
/// comparison.
#[test]
fn wp893_two_definitions_that_a_space_makes_differ() {
    let main = |name: &str| {
        format!(
            "{}#define NAME {name}::f()
#define NAME {name}{GAP}::f()
#define SHOW(x) TEXT(x)
const char *printed() {{ return SHOW(NAME); }}
",
            space(name)
        )
    };
    let (source, image) = (main("legacy"), main("acme"));
    let files = [("a.cpp", &*source, &*image)];
    each(|compiler, flags| {
        let at = ("defined", compiler, flags);
        let (said, _) = judged(at, &files, &[("a.cpp", &["a.cpp"])], &PAIR);
        assert_eq!(accepted(&said[0]).len(), 1, "{compiler} {flags:?}");
    });
}

/// §4: a reader whose argument has no gap, and one with a gap beyond its file.
#[test]
fn wp893_without_a_place_for_a_space_nothing_is_accepted() {
    let main = |name: &str, end: &str| {
        format!("{}const char *a() {{ return TEXT({name}::f()); }}{end}", space(name))
    };
    let (source, image) = (main("legacy", ""), main("acme", ""));
    let (far, far_image) = (format!("{source}{GAP}"), format!("{image}{GAP}"));
    each(|compiler, flags| {
        let one = |source, image| {
            let files = [("a.cpp", source, image)];
            judged(("no-gap", compiler, flags), &files, &[("a.cpp", &["a.cpp"])], &PAIR).0.remove(0)
        };
        let said = one(&source, &image);
        assert!(why(&said).ends_with(": it does not come from a printed argument"), "{said:?}");
        let said = one(&far, &far_image);
        assert!(why(&said).ends_with("/a.cpp") && why(&said).contains(": its place is not in "));
    });
}

/// §4: `AArch64` reaches a constant in two lines, and both are slots. The texts are
/// accepted there too, and a literal beside them that reads alike is not.
#[test]
fn wp893_a_load_of_two_lines_is_accepted() {
    let main = |name: &str, printed: &str| {
        format!("{}const char *a() {{ return {printed}; }}\n", space(name))
    };
    let of = |name: &str| main(name, &format!("TEXT({name}{GAP}::f())"));
    // The changed constant is a literal, and an argument is printed elsewhere.
    let beside = |name: &str| {
        let printed = format!("const char *b() {{ return TEXT({name}{GAP}::f()); }}\n");
        main(name, &format!("text(\"{name}::f()\", 0)")) + &printed
    };
    for level in ["-O0", "-O2"] {
        let one = |tag, source: &str, image: &str| {
            let at = (tag, "clang++-19", &["--target=aarch64-linux-gnu", level][..]);
            judged(at, &[("a.cpp", source, image)], &[("a.cpp", &["a.cpp"])], &PAIR).0.remove(0)
        };
        let said = one("two-lines", &of("legacy"), &of("acme"));
        assert_eq!(accepted(&said).len(), 1, "{level}");
        let said = one("two-lines-literal", &beside("legacy"), &beside("acme"));
        assert!(why(&said).ends_with(": it does not come from a printed argument"), "{said:?}");
    }
}
