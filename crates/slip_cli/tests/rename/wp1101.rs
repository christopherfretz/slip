//! `spec/landed/edits/WP-1101.md`, `spec/edits.md` §5.3: `friend class X;` is
//! the first mention of `X` in one reader, which writes the new name as a
//! literal, and names a declared `X` in another, whose edit must denote the
//! class. They are one edit, and it must denote the class. Work package WP-1101.
//!
//! In every program `@` marks a place where the renamed entity `n::X` is named:
//! the tree is the text with `X` there, and what a rename must write is the text
//! with `U`. Both are compiled and linked by the reference compiler.

use super::{Out, Tree, oracle, run_bounded};

type File<'a> = (&'a str, &'a str);

const UNITS: [&str; 2] = ["src/a.cpp", "src/b.cpp"];
const CLASS: &str = "class";

/// A reader that has the header alone.
const ALONE: File<'_> = ("src/a.cpp", "#include \"h.h\"\nint main() {}\n");
/// A reader that has declared the class before the header.
const AFTER: File<'_> = ("src/b.cpp", "namespace n { class @; }\n#include \"h.h\"\n");

struct End<'a> {
    t: Tree,
    out: Out,
    files: &'a [File<'a>],
}

/// Compiles and links what the tree holds.
#[track_caller]
fn builds(t: &Tree) {
    let mut c = oracle::oracle().link();
    c.env("TMPDIR", t.path("")).current_dir(t.path(""));
    c.args(["-std=gnu++23", "-w", "-o", "m"]).args(UNITS);
    let out = run_bounded(c);
    assert_eq!(out.code(), Some(0), "{out:?}");
}

/// `slip rename` of `n::X` to `U`, a name that is free in `m`, over the two
/// readers of `files`.
#[track_caller]
fn rename<'a>(name: &str, kind: &str, files: &'a [File<'a>]) -> End<'a> {
    let t = Tree::new(&format!("wp1101-{name}"));
    for (path, text) in files {
        t.write(path, &text.replace('@', "X"));
    }
    t.db(&UNITS);
    t.write("cdb.json", &t.read("cdb.json").replace("c++17", "gnu++23"));
    builds(&t);
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        "n::X",
        "--to",
        "U",
        "--kind",
        kind,
        "--free-in",
        "m",
        "--owned",
        "src",
        "--store",
        "store",
        "--write",
    ]);
    End { t, out, files }
}

impl End<'_> {
    /// Verified; each marked place is one edit, and nothing else is changed.
    #[track_caller]
    fn verified(&self) -> &Self {
        assert!(self.out.stdout.lines().any(|l| l == "state verified"), "{:?}", self.out);
        assert_eq!(self.out.code(), Some(0), "{:?}", self.out);
        let marks: usize = self.files.iter().map(|(_, text)| text.matches('@').count()).sum();
        let places = format!("renamed {marks} places; 0 written unjudged; 0 left");
        assert!(self.out.has_line(&places), "{places}: {:?}", self.out);
        for (path, text) in self.files {
            assert_eq!(self.t.read(path), text.replace('@', "U"), "{path}");
        }
        builds(&self.t);
        self
    }

    /// How many edits must denote the class (`spec/verify.md` §10).
    #[track_caller]
    fn spellings(&self, want: u64) {
        let line = self.out.value("overlay").unwrap_or_else(|| panic!("{:?}", self.out));
        assert!(line.ends_with(&format!(", spellings {want}")), "{:?}", self.out);
    }

    /// Nothing is written.
    #[track_caller]
    fn unwritten(&self) {
        assert_eq!(self.out.code(), Some(1), "{:?}", self.out);
        for (path, text) in self.files {
            assert_eq!(self.t.read(path), text.replace('@', "X"), "{path}");
        }
    }
}

const H: &str = "src/h.h";

/// The friend line declares the class in one reader and names it in the other.
#[test]
fn wp1101_a_friend_is_the_first_mention_in_one_reader() {
    let header = "namespace m {}\n\
         namespace n { struct S { class Bits { friend class @; int x; }; }; }\n";
    // `a.cpp` has no reference at the line, and `b.cpp` answers for the edit.
    rename("one", CLASS, &[(H, header), ALONE, AFTER]).verified().spellings(1);
}

/// One token of a list file is a friend that declares the class in one reader
/// and the type of a member in the other, which does not read the header.
#[test]
fn wp1101_a_token_of_a_list_is_a_friend_in_one_reader() {
    let list = ("src/list.def", "HANDLE(@)\n");
    let header = "namespace m {}\nnamespace n { class @ {}; struct S {\n\
         #define HANDLE(N) friend class N;\n#include \"list.def\"\n#undef HANDLE\n}; }\n";
    let other = "namespace n { class @; struct T {\n\
         #define HANDLE(N) N *p;\n#include \"list.def\"\n#undef HANDLE\n}; }\n";
    rename("list", CLASS, &[list, (H, header), ALONE, ("src/b.cpp", other)]).verified();
    // The same with no class before the friend: one reader declares the class
    // by the token, and the other names it.
    let header = header.replace("class @ {}; ", "");
    rename("list-first", CLASS, &[list, (H, &header), ALONE, ("src/b.cpp", other)]).verified();
}

/// No reader has a reference at the line, so an edit that must denote the class
/// would be seen by none (`spec/verify.md` §10.3, `unseen`).
#[test]
fn wp1101_a_friend_is_the_first_mention_in_both_readers() {
    let header = "namespace m {}\n\
         namespace n { struct S { class Bits { friend class @; int x; }; }; }\n";
    let second = ("src/b.cpp", "#include \"h.h\"\nint y;\n");
    rename("both", CLASS, &[(H, header), ALONE, second]).verified().spellings(0);
}

/// With either class-key, and the class defined below in the same header.
#[test]
fn wp1101_a_friend_before_the_definition_in_the_header() {
    let header = |key: &str| {
        format!(
            "namespace m {{}}\nnamespace n {{\n\
             class Bits {{ friend {key} @; int x = 0; }};\n\
             {key} @ {{ public: int get(const Bits &b) {{ return b.x; }} }};\n}}\n"
        )
    };
    for key in ["struct", "class"] {
        let header = header(key);
        let after = AFTER.1.replace("class", key);
        rename(key, CLASS, &[(H, &header), ALONE, ("src/b.cpp", &after)]).verified();
    }
}

/// In the pattern of a class template, which one reader instantiates.
#[test]
fn wp1101_a_friend_of_a_class_template() {
    let header = "#pragma once\nnamespace m {}\n\
         namespace n { template <class T> struct S { friend class @; T x; }; }\n";
    let after = "namespace n { class @; }\n#include \"h.h\"\nn::S<int> s;\n";
    rename("template", CLASS, &[(H, header), ALONE, ("src/b.cpp", after)]).verified().spellings(1);
}

/// Every friend that names a declared class must denote it: one with a
/// class-key, a qualified one and one without a class-key.
#[test]
fn wp1101_a_friend_that_declares_nothing_must_denote_the_class() {
    let header = "namespace m {}\nnamespace n { class @;\n\
         struct S { friend class @; friend class ::n::@; friend @; int x; }; }\n";
    rename("others", CLASS, &[(H, header), ALONE, AFTER]).verified().spellings(3);
}

/// A friend function has a declaration at the line in every reader.
#[test]
fn wp1101_a_friend_function_first_declared_by_its_friend_line() {
    let header = "namespace m {}\n\
         namespace n { class Bits { friend int @(const Bits &); int x = 3; }; }\n";
    let after = "namespace n { class Bits; int @(const Bits &); }\n#include \"h.h\"\n\
         int n::@(const Bits &b) { return b.x; }\n\
         int use(const n::Bits &b) { return @(b); }\n";
    rename("function", "function", &[(H, header), ALONE, ("src/b.cpp", after)]).verified();
    let second = ("src/b.cpp", "#include \"h.h\"\nint y;\n");
    rename("function-both", "function", &[(H, header), ALONE, second]).verified();
}

/// The same at a name that is no friend's: `class X *p;` declares `n::X` in one
/// reader and refers to it in the other.
#[test]
fn wp1101_an_elaborated_type_is_the_first_mention_in_one_reader() {
    let header = "namespace m {}\nnamespace n { struct Bits { class @ *p; }; }\n";
    rename("elaborated", CLASS, &[(H, header), ALONE, AFTER]).verified().spellings(1);
    // In both readers, and in none.
    let second = ("src/b.cpp", "#include \"h.h\"\nint y;\n");
    rename("elaborated-both", CLASS, &[(H, header), ALONE, second]).verified().spellings(0);
    let header = "namespace m {}\nnamespace n { class @; struct Bits { class @ *p; }; }\n";
    rename("elaborated-none", CLASS, &[(H, header), ALONE, AFTER]).verified().spellings(1);
}

/// The friend of a class of another namespace is that namespace's `X`.
#[test]
fn wp1101_a_friend_of_another_namespace_stays() {
    let header = "namespace m {}\n\
         namespace other { struct B { friend class X; int x; }; }\n\
         namespace n { struct Bits { friend class @; int x; }; class @ {}; }\n";
    let after = "namespace other { class X; }\nnamespace n { class @; }\n#include \"h.h\"\n";
    rename("other", CLASS, &[(H, header), ALONE, ("src/b.cpp", after)]).verified();
}

/// The friend of a local class is a class of the function's scope
/// ([class.friend]/11). The front end leaves the function undecided, so nothing
/// is written, and the two places to edit are the ones of `n::X`.
#[test]
fn wp1101_a_friend_of_a_local_class_stays() {
    let header = "namespace m {}\nnamespace n { class @;\n\
         inline int f() { struct L { friend class X; int x; }; return sizeof(L); } }\n";
    let files = [(H, header), ALONE, AFTER];
    let end = rename("local", CLASS, &files);
    assert!(end.out.has_line("state not_verified"), "{:?}", end.out);
    assert!(end.out.has_line("finding indeterminate n::f()"), "{:?}", end.out);
    assert!(end.out.has_line("renamed 2 places; "), "{:?}", end.out);
    end.unwritten();
}

/// A new name that a member of the class around the friend takes: the edit does
/// not denote the class in the reader that answers for it, and the comparison of
/// the class around finds another friend in both. In a class, and in the pattern
/// of a template that none instantiates.
#[test]
fn wp1101_a_friend_captured_by_a_member_is_refused() {
    for (name, head) in [("captured", ""), ("captured-template", "template <class T> ")] {
        let header = format!(
            "namespace m {{}}\nnamespace n {{ {head}struct S {{ struct U {{}}; \
                 friend class @; int x; }}; }}\n"
        );
        let files = [(H, header.as_str()), ALONE, AFTER];
        let end = rename(name, CLASS, &files);
        assert!(end.out.has_line("state not_verified"), "{name}: {:?}", end.out);
        let found = "finding added n::S::<friend n::S::U>: 2 observer(s)";
        assert!(end.out.has_line(found), "{name}: {:?}", end.out);
        end.unwritten();
    }
}
