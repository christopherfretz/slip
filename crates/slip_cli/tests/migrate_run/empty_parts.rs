//! The parts of a namespace opening that is split between what stays and what
//! moves (`spec/migrate.md` §4.4, `docs/wp/WP-932.md`): one that would hold no
//! declaration is not written.
//!
//! Every program returns 7 before and after the move.

use super::emitted_images::{Compiler, Program, Ran, clang, gccs};
use super::wp463_ladders::rows;
use super::wp636_stays::first_rejection;
use super::*;

const JUDGED: &str = "--judged-control";
/// The read-only class that the owned header declares again.
const DATE: &str =
    "#pragma once\nnamespace legacy { namespace vend { struct Date { int d; }; } }\n";
/// Uses it beside the class that moves.
const USE: &str =
    "int main() { legacy::vend::Date d{3}; legacy::proj::Rec r{&d, 4}; return r.d->d + r.v; }\n";
const REC: &str = "namespace proj { struct Rec { vend::Date *d; int v; }; }\n";
/// The owned opening after the move, with nothing before or after `vend`.
const AROUND: &str = "+} namespace legacy { namespace vend { struct Date; } } namespace acme {\n";

fn compilers(what: &str) -> Vec<Compiler> {
    gccs(what).into_iter().chain([clang()]).collect()
}

/// An owned header `h.h` behind the read-only `dep/dep.h`, and what `m.cpp` has
/// after it.
struct Shape<'a> {
    tag: &'a str,
    dep: &'a str,
    header: &'a str,
    main: &'a str,
    /// More headers, by path.
    more: &'a [(&'a str, &'a str)],
}

impl Shape<'_> {
    fn run(&self, compiler: &Compiler, standard: &str) -> Ran {
        let main = format!("#include \"h.h\"\n{}", self.main);
        let tag = format!("empty-part-{}", self.tag);
        let files = [&[("h.h", self.header)], self.more].concat();
        Program { tag: &tag, dep: self.dep, main: &main }.run_beside(
            compiler,
            standard,
            JUDGED,
            &[],
            &files,
        )
    }

    /// Published with every compiler, and the value is the same. `check` has the
    /// patch and the image.
    fn published(&self, standards: &[&str], check: impl Fn(&str, &Image)) {
        for compiler in &compilers(self.tag) {
            for standard in standards {
                let ran = self.run(compiler, standard);
                let stop = get_str(&ran.summary, "stop_reason");
                assert_eq!(stop, Some("refusal_free"), "{}: {}", ran.at, ran.said);
                assert!(!ran.patch.is_empty(), "{}: {}", ran.at, ran.said);
                let image = Image::write(&ran, standard);
                assert_eq!(image.values(compiler), [Some(7); 2], "{}: {}", ran.at, ran.patch);
                check(&ran.patch, &image);
            }
        }
    }

    /// The same with C++20, where `lines` are the new lines of `h.h`.
    fn becomes(&self, lines: &[&str], check: impl Fn(&Image)) {
        self.published(&["c++20"], |patch, image| {
            let of_header = patch.split("+++ ").find(|part| part.starts_with("h.h\n"));
            let new: Vec<_> = of_header
                .unwrap_or_else(|| panic!("{}: {patch}", self.tag))
                .lines()
                .filter_map(|line| line.strip_prefix('+'))
                .collect();
            assert_eq!(new, lines, "{}", self.tag);
            check(image);
        });
    }
}

/// The published tree beside its source.
struct Image {
    trees: [PathBuf; 2],
    standard: String,
}

impl Image {
    fn write(ran: &Ran, standard: &str) -> Self {
        let trees = ["src", "image"].map(|dir| ran.root.join(dir));
        fs::create_dir_all(trees[1].join("dep")).unwrap();
        for dir in ["", "dep"] {
            for file in fs::read_dir(trees[0].join(dir)).unwrap().map(Result::unwrap) {
                if file.file_type().unwrap().is_file() {
                    fs::copy(file.path(), trees[1].join(dir).join(file.file_name())).unwrap();
                }
            }
        }
        let vfs = json::parse(&fs::read(ran.root.join("vfs.json")).unwrap()).unwrap();
        for dir in rows(&vfs, "roots") {
            let to = Path::new(get_str(dir, "name").unwrap()).strip_prefix(&trees[0]).unwrap();
            for file in rows(dir, "contents") {
                let [name, text] = ["name", "external-contents"].map(|k| get_str(file, k).unwrap());
                fs::copy(text, trees[1].join(to).join(name)).unwrap();
            }
        }
        Self { trees, standard: standard.to_owned() }
    }

    /// What the source and the image return.
    fn values(&self, compiler: &Compiler) -> [Option<i32>; 2] {
        self.trees.each_ref().map(|tree| {
            let mut build = (compiler.build)();
            build.arg(format!("-std={}", self.standard)).arg("-w").arg(tree.join("m.cpp"));
            let out = build.arg("-o").arg(tree.join("prog")).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            proc::program(tree.join("prog")).status().unwrap().code()
        })
    }

    /// Whether the image declares the namespace `name` of `outer`: a variable of
    /// that name is then an error.
    fn declares(&self, outer: &str, name: &str) -> bool {
        let probe = self.trees[1].join("probe.cpp");
        let text = format!("#include \"m.cpp\"\nnamespace {outer} {{ extern int {name}; }}\n");
        fs::write(&probe, text).unwrap();
        let mut parse = (clang().build)();
        parse.arg(format!("-std={}", self.standard)).args(["-w", "-fsyntax-only"]).arg(&probe);
        let out = parse.output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        let taken = said.contains(&format!("redefinition of '{name}' as different kind of symbol"));
        assert_eq!(out.status.success(), !taken, "{said}");
        taken
    }
}

/// The forward declaration into the read-only namespace stays, and `acme::vend`
/// is not declared. A reader that searches both namespaces, or a header that
/// does, found two of them.
#[test]
fn a_forward_declaration_that_stays_leaves_no_empty_copy_of_its_namespace() {
    let opening = format!("namespace legacy {{\nnamespace vend {{ struct Date; }}\n{REC}}}\n");
    let main = "using namespace legacy;
using namespace acme;
int f() { vend::Date d{3}; proj::Rec r{&d, 4}; return r.d->d + r.v; }
int main() { return f(); }
";
    let read = main.replace("using namespace acme;\n", "");
    let searched = format!("#pragma once\nusing namespace acme;\n{opening}");
    let plain = format!("#pragma once\n{opening}");
    let known = format!("{DATE}namespace acme {{ }}\n");
    for (tag, header, main) in [("reader", &*plain, main), ("header", &*searched, &*read)] {
        Shape { tag, dep: &known, header, main, more: &[] }.published(
            &["c++20"],
            |patch, image| {
                assert!(patch.contains(AROUND), "{patch}");
                assert!(!patch.contains("acme { namespace vend"), "{patch}");
                // The reader's own text still says `vend::Date`.
                assert!(!patch.contains("::legacy::vend::Date d{3}"), "{patch}");
                assert!(!image.declares("acme", "vend") && image.declares("acme", "proj"));
            },
        );
    }
}

/// The shape of real code: a read-only header that searches both namespaces
/// names `vend::Date` in its own text, which no edit can reach. With an empty
/// `acme::vend` that is `reference to 'vend' is ambiguous`, and nothing moved.
/// The same in the body of a macro that owned code expands.
#[test]
fn a_read_only_reader_that_searches_both_namespaces_finds_one() {
    let header =
        format!("#pragma once\nnamespace legacy {{\nnamespace vend {{ struct Date; }}\n{REC}}}\n");
    let both = "#pragma once\nnamespace acme { }\nusing namespace legacy; using namespace acme;\n";
    let own = format!("{both}inline vend::Date *g;\n");
    let body = format!("{both}#define DATE_VAR(name) vend::Date *name\n");
    let main = "int main() { legacy::vend::Date d{3}; g = &d; legacy::proj::Rec r{g, 4}; return r.d->d + r.v; }\n";
    let own_main = format!("#include \"dep/reader.h\"\n{main}");
    let body_main = format!("#include \"dep/reader.h\"\nDATE_VAR(g);\n{main}");
    for (tag, reader, main) in [("own-text", &own, &own_main), ("macro-body", &body, &body_main)] {
        let more = [("dep/reader.h", &**reader)];
        let shape = Shape { tag, dep: DATE, header: &header, main, more: &more };
        shape.published(&["c++20", "c++23"], |patch, image| {
            assert!(patch.contains(AROUND), "{patch}");
            assert!(patch.contains("acme::proj::Rec r{g, 4}"), "{patch}");
            assert!(!image.declares("acme", "vend") && image.declares("acme", "proj"));
        });
    }
}

/// No level of a chain is written that would hold only empty ones. A level with
/// a declaration that moves is.
#[test]
fn a_chain_of_openings_is_written_down_to_its_last_declaration() {
    let dep =
        "#pragma once\nnamespace legacy { namespace a { namespace b { struct X { int d; }; } } }\n";
    let main =
        "int main() { legacy::a::b::X d{3}; legacy::proj::Rec r{&d, 4}; return r.d->d + r.v; }\n";
    let after = "namespace proj { struct Rec { ::legacy::a::b::X *d; int v; }; } }";
    for (tag, before, split, a) in [
        (
            "chain",
            "namespace a { namespace b { struct X; } }",
            "namespace acme { } namespace legacy { namespace a { namespace b { struct X; } } } \
             namespace acme {",
            false,
        ),
        (
            "chain-short",
            "namespace a::b { struct X; }",
            "namespace acme { } namespace legacy { namespace a::b { struct X; } } namespace acme {",
            false,
        ),
        (
            "chain-mover",
            "namespace a { namespace b { struct X; } struct Q { int q; }; }",
            "namespace acme { namespace a { }} namespace legacy { namespace a { namespace b \
             { struct X; } }} namespace acme { namespace a { struct Q { int q; }; }",
            true,
        ),
    ] {
        let rec = after.replace("::legacy::", "");
        let header = format!("#pragma once\nnamespace legacy {{ {before}\n{rec}\n");
        Shape { tag, dep, header: &header, main, more: &[] }.becomes(&[split, after], |image| {
            assert_eq!(image.declares("acme", "a"), a, "{tag}");
            assert!(!a || !image.declares("acme::a", "b"), "{tag}");
        });
    }
}

/// Openings that follow each other and only stay are one part, with nothing
/// empty between them. A directive between them is still where it was.
#[test]
fn openings_that_stay_side_by_side_are_one_part() {
    let vend = "namespace vend { struct Date; }";
    let after = "namespace proj { struct Rec { ::legacy::vend::Date *d; int v; }; }";
    let one = "} namespace legacy { namespace vend { struct Date; }";
    let last = "namespace vend { struct Date; } } namespace acme {";
    let around = AROUND.trim_matches(['+', '\n']);
    for (tag, between, lines) in [
        ("two", "", [one, last, after]),
        ("two-directive", "#define BETWEEN 1\n", [around, around, after]),
    ] {
        let header =
            format!("#pragma once\nnamespace legacy {{\n{vend}\n{between}{vend}\n{REC}}}\n");
        let lines = [&["namespace acme {"], &lines[..]].concat();
        Shape { tag, dep: DATE, header: &header, main: USE, more: &[] }
            .becomes(&lines, |image| assert!(!image.declares("acme", "vend")));
    }
}

/// A declaration that moves beside the one that stays keeps its opening. The
/// opening is then written on both sides of the cut, also where nothing is left
/// before it: `acme::vend` is in the image with or without that part.
#[test]
fn a_part_that_keeps_a_declaration_is_written() {
    let header = format!(
        "#pragma once\nnamespace legacy {{\nnamespace vend {{ struct Date; struct Own {{ int o; }}; }}\n{REC}}}\n"
    );
    let split = "namespace vend { }} namespace legacy { namespace vend { struct Date; }} \
                 namespace acme { namespace vend { struct Own { int o; }; }";
    let after = "namespace proj { struct Rec { ::legacy::vend::Date *d; int v; }; }";
    Shape { tag: "beside", dep: DATE, header: &header, main: USE, more: &[] }.becomes(
        &["namespace acme {", split, after],
        |image| {
            assert!(image.declares("acme", "vend"));
        },
    );
}

/// The other side: a macro writes the head of the root, which stays `legacy`, and
/// the first declaration that moves is the first one of a nested opening. No
/// `legacy::proj` is left behind. One with a declaration that stays is.
#[test]
fn the_staying_side_has_no_empty_part_either() {
    let with_old =
        format!("{DATE}namespace legacy {{ namespace proj {{ struct Old {{ int o; }}; }} }}\n");
    let main =
        "int main() { legacy::vend::Date d{3}; legacy::proj::deep::Rec r{4}; return d.d + r.v; }\n";
    let inner = "namespace deep { struct Rec { int v; }; } }";
    let [open, vend] = [
        "#pragma once\n#define OPEN namespace legacy {\nOPEN\n",
        "namespace vend { struct Date; }",
    ];
    let moved = format!("}} namespace acme {{ namespace proj {{ {inner}");
    let around = AROUND.trim_matches(['+', '\n']);
    let beside =
        format!("namespace proj {{ struct Old; }}}} namespace acme {{ namespace proj {{ {inner}");
    for (tag, header, lines, old) in [
        (
            "root-last",
            format!("{open}namespace proj {{ {inner}\n{vend}\n}}\n"),
            vec![&*moved, around],
            false,
        ),
        (
            "root-first",
            format!("{open}{vend}\nnamespace proj {{ {inner}\n}}\n"),
            vec![&*moved],
            false,
        ),
        (
            "root-beside",
            format!("{open}namespace proj {{ struct Old; {inner}\n}}\n"),
            vec![&*beside],
            true,
        ),
    ] {
        // Without the read-only `proj` the image itself has to say what is declared.
        let dep = if old { &*with_old } else { DATE };
        Shape { tag, dep, header: &header, main, more: &[] }.becomes(&lines, |image| {
            assert_eq!(image.declares("legacy", "proj"), old, "{tag}");
            assert!(image.declares("acme::proj", "deep"), "{tag}");
        });
    }
}

/// An inline namespace and an unnamed one are left out like any other. Nothing is
/// found through an empty one, and what stays is in the one part that is left, so
/// no name changes its meaning. Before, the cut inside an inline namespace had to
/// write it again and was refused, and nothing moved.
#[test]
fn an_inline_or_unnamed_namespace_that_only_stays_is_left_out() {
    let dep = DATE.replace("{ namespace", "{ inline namespace");
    let header = format!(
        "#pragma once\nnamespace legacy {{\ninline namespace vend {{ struct Date; }}\n{REC}}}\n"
    );
    let split = "} namespace legacy { inline namespace vend { struct Date; } } namespace acme {";
    let after = "namespace proj { struct Rec { ::legacy::vend::Date *d; int v; }; }";
    Shape { tag: "inline", dep: &dep, header: &header, main: USE, more: &[] }.becomes(
        &["namespace acme {", split, after],
        |image| {
            assert!(!image.declares("acme", "vend"));
        },
    );

    let dep = "#pragma once\nnamespace legacy { namespace { struct U { int f(); }; } }\n";
    let header = "#pragma once\nnamespace legacy {\nnamespace { int U::f() { return 3; } }\n\
                  namespace proj { struct Rec { int v; }; }\n}\n";
    let main = "int main() { return legacy::U{}.f() + legacy::proj::Rec{4}.v; }\n";
    let split = "} namespace legacy { namespace { int U::f() { return 3; } } } namespace acme {";
    Shape { tag: "unnamed", dep, header, main, more: &[] }
        .becomes(&["namespace acme {", split], |_| ());
}

/// A namespace that the source writes empty is not a part of a split. It moves
/// as before, and keeps the opening that it is in.
#[test]
fn a_namespace_that_the_source_writes_empty_moves_as_before() {
    let header = format!(
        "#pragma once\nnamespace legacy {{\nnamespace none {{ }}\n\
         namespace vend {{ struct Date; namespace nil {{ }} }}\n{REC}}}\n"
    );
    let split = "namespace vend { }} namespace legacy { namespace vend { struct Date; }} \
                 namespace acme { namespace vend { namespace nil { } }";
    let after = "namespace proj { struct Rec { ::legacy::vend::Date *d; int v; }; }";
    Shape { tag: "source-empty", dep: DATE, header: &header, main: USE, more: &[] }.becomes(
        &["namespace acme {", split, after],
        |image| {
            assert!(image.declares("acme", "none") && image.declares("acme::vend", "nil"));
        },
    );
    // With nothing that stays the opening is not split.
    let header =
        "#pragma once\nnamespace legacy {\nnamespace none { }\nstruct Rec { int v; };\n}\n";
    let main = "int main() { return legacy::Rec{7}.v; }\n";
    Shape { tag: "source-empty-whole", dep: DATE, header, main, more: &[] }
        .becomes(&["namespace acme {"], |image| assert!(image.declares("acme", "none")));
}

/// Moved text that named the empty part. A directive is written toward the
/// namespace that is left, and moves: with the empty part it nominated that one,
/// and the run refused it. An alias is not written again: the first image does
/// not parse, the judge refuses it, and the next plan keeps the alias where its
/// target is. With the empty part the alias moved too, and named that part. A run
/// that may judge only two images ends before that plan, with nothing.
#[test]
fn moved_text_that_named_the_empty_part_is_judged() {
    let header = |uses: &str, name: &str| {
        format!(
            "#pragma once\nnamespace legacy {{\nnamespace vend {{ struct Date; }}\n\
             namespace proj {{ {uses} struct Rec {{ {name} *d; int v; }}; }}\n}}\n"
        )
    };
    let text = header("using namespace vend;", "Date");
    let after = "namespace proj { using namespace ::legacy::vend; struct Rec { ::legacy::vend::Date *d; int v; }; }";
    let around = AROUND.trim_matches(['+', '\n']);
    Shape { tag: "directive", dep: DATE, header: &text, main: USE, more: &[] }.becomes(
        &["namespace acme {", around, after],
        |image| {
            assert!(!image.declares("acme", "vend"));
        },
    );
    let text = header("namespace v = vend;", "v::Date");
    let own = "namespace proj { }} namespace legacy { namespace proj { namespace v = vend; }} \
               namespace acme { namespace proj { struct Rec { ::legacy::vend::Date *d; int v; }; }";
    let shape = Shape { tag: "alias", dep: DATE, header: &text, main: USE, more: &[] };
    shape.becomes(&["namespace acme {", around, own], |image| {
        assert!(!image.declares("acme", "vend") && !image.declares("acme::proj", "v"));
    });
    for compiler in &compilers("an alias of the empty part") {
        let ran = shape.run(compiler, "c++20");
        let first = first_rejection(&ran.summary);
        let named = |row: &String| row.contains("expected namespace name");
        assert!(first.iter().any(named), "{}: {first:?}", ran.at);
    }
}

/// NOT COVERED: a directive or an inclusion beside the declaration that stays is
/// a row of the opening, on neither side, and keeps the cuts inside it, with an
/// empty `acme::vend`.
#[test]
fn limit_a_part_with_only_a_directive_is_written() {
    let after = "namespace proj { struct Rec { ::legacy::vend::Date *d; int v; }; }";
    let date =
        "}} namespace legacy { namespace vend { struct Date; }} namespace acme { namespace vend {";
    let whole = format!("namespace vend {{ {date}");
    let closed = format!("{date} }}");
    for (tag, body, line) in [
        ("limit-before", "\n#define DATE_DECLARED 1\nstruct Date; }", &*closed),
        ("limit-after", " struct Date;\n#define DATE_DECLARED 1\n}", &*whole),
        ("limit-condition", "\n#ifndef NO_DATE\nstruct Date;\n#endif\n}", date),
        ("limit-inclusion", " struct Date;\n#include \"part.inc\"\n}", &*whole),
    ] {
        let header =
            format!("#pragma once\nnamespace legacy {{\nnamespace vend {{{body}\n{REC}}}\n");
        let part = [("part.inc", "/* no declaration */\n")];
        let more = if tag == "limit-inclusion" { &part[..] } else { &[] };
        Shape { tag, dep: DATE, header: &header, main: USE, more }.becomes(
            &["namespace acme {", line, after],
            |image| {
                assert!(image.declares("acme", "vend"), "{tag}");
            },
        );
    }
}

/// A comment and a lone `;` have no row, so an opening with only these beside
/// what stays is one that holds nothing else. Their text goes with it.
#[test]
fn text_without_a_row_goes_with_the_opening_that_stays() {
    let after = "namespace proj { struct Rec { ::legacy::vend::Date *d; int v; }; }";
    for (tag, body) in
        [("comment", "/* before */ struct Date; /* after */"), ("semicolon", "; struct Date; ;")]
    {
        let header =
            format!("#pragma once\nnamespace legacy {{\nnamespace vend {{ {body} }}\n{REC}}}\n");
        let split =
            format!("}} namespace legacy {{ namespace vend {{ {body} }} }} namespace acme {{");
        Shape { tag, dep: DATE, header: &header, main: USE, more: &[] }.becomes(
            &["namespace acme {", &split, after],
            |image| {
                assert!(!image.declares("acme", "vend"), "{tag}");
            },
        );
    }
}
