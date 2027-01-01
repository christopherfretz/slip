//! The parts of a namespace opening that is split between what stays and what
//! moves (`spec/migrate.md` §4.4, `docs/wp/WP-932.md`): one that would hold no
//! declaration is not written.
//!
//! Every program returns 7 before and after the move.

use super::emitted_images::{Compiler, Program, Ran, clang, gccs};
use super::one_pass::ONE_PASS;
use super::wp463_ladders::rows;
use super::wp636_stays::{control, first_rejection};
use super::*;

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
        Program { tag: &tag, dep: self.dep, main: &main }.run_options(
            compiler,
            standard,
            ONE_PASS,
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

/// An unnamed namespace is left out like any other. Nothing is found through an empty
/// one, and what stays is in the one part that is left.
#[test]
fn an_unnamed_namespace_that_only_stays_is_left_out() {
    let dep = "#pragma once\nnamespace legacy { namespace { struct U { int f(); }; } }\n";
    let header = "#pragma once\nnamespace legacy {\nnamespace { int U::f() { return 3; } }\n\
                  namespace proj { struct Rec { int v; }; }\n}\n";
    let main = "int main() { return legacy::U{}.f() + legacy::proj::Rec{4}.v; }\n";
    let split = "} namespace legacy { namespace { int U::f() { return 3; } } } namespace acme {";
    Shape { tag: "unnamed", dep, header, main, more: &[] }.becomes(
        &["namespace acme {", split],
        |image| {
            let text = |file: &str| fs::read_to_string(image.trees[1].join(file)).unwrap();
            let after =
                header.replace("legacy {\nnamespace { int U::f() { return 3; } }", "acme {\n");
            let after = after.replace("acme {\n\n", &format!("acme {{\n{split}\n"));
            assert_eq!(text("h.h"), after);
            assert!(text("m.cpp").ends_with(&main.replace("legacy::proj", "acme::proj")));
        },
    );
}

/// Moves whatever `h.h` does.
const OTHER: &str =
    "#pragma once\nnamespace legacy { struct Other { int v; }; inline int two() { return 2; } }\n";

/// A run over `h.h` and `other.h`, where `dep` declares `Date` and `policy` may keep it.
/// `uses` is a value that `main` adds to 5.
fn beside_other(tag: &str, dep: &str, body: &str, policy: &str, uses: &str) -> judged_runs::Ran {
    let header = format!("#pragma once\n#include \"dep/dep.h\"\n{body}");
    let main = format!(
        "#include \"h.h\"\n#include \"other.h\"\nint main() {{ legacy::Other o{{3}}; \
         return o.v + legacy::two() + {uses} == 5 ? 0 : 1; }}\n"
    );
    let files = [("dep/dep.h", dep), ("h.h", &*header), ("other.h", OTHER), ("m.cpp", &*main)];
    judged_runs::run_between(["legacy", "acme"], tag, &files, policy, "c++20")
}

/// An opening of an inline namespace is not cut around. One opening can have the `inline`
/// that another is written without, and an image with the two on different sides has a
/// namespace that is no longer inline. The judge refuses it, and all that the reader reads
/// would be held. With the cuts inside the map refuses to write the opening again: `h.h`
/// stays as it is, and the other header moves.
#[test]
#[allow(clippy::too_many_lines, reason = "one table of nine programs")]
fn an_opening_of_an_inline_namespace_is_not_cut_around() {
    let dep = |path: &str, close: &str| {
        format!(
            "#pragma once\nnamespace legacy {{ {path} {{ struct Date {{ int d; }}; }} }}{close}\n"
        )
    };
    let v1 = dep("inline namespace v1", "");
    let w_v1 = dep("namespace w { inline namespace v1", " }");
    let v1_w = dep("inline namespace v1 { namespace w", " }");
    let a_v1_w = dep("namespace a { inline namespace v1 { namespace w", " } }");
    let none = "#pragma once\n".to_owned();
    let unnamed =
        "#pragma once\nnamespace legacy { inline namespace { struct U { int f(); }; } }\n"
            .to_owned();
    let [date, rec] = ["{ struct Date; }", "{ struct Rec { int v; }; }"];
    let keep = "stay legacy::v1::Date\n";
    let both = "legacy::Date{0}.d + legacy::Rec{0}.v";
    let root = |body: String| format!("namespace legacy {{\n{body}\n}}\n");
    for (tag, dep, body, policy, uses) in [
        // The first `inline` stays, and the opening that moves is written without.
        (
            "inline-first",
            &v1,
            root(format!("inline namespace v1 {date}\nnamespace v1 {rec}")),
            "",
            "0",
        ),
        (
            "inline-both",
            &v1,
            root(format!("inline namespace v1 {date}\ninline namespace v1 {rec}")),
            "",
            "0",
        ),
        // The first `inline` moves, and the opening that stays is written without.
        (
            "inline-moves",
            &none,
            root(format!(
                "inline namespace v1 {rec}\nnamespace v1 {{ struct Date {{ int d; }}; }}"
            )),
            keep,
            both,
        ),
        // The same where a macro writes the head of the root: the first cut.
        (
            "inline-macro-root",
            &none,
            format!(
                "#define OPEN namespace legacy {{\nOPEN\ninline namespace v1 {rec}\n\
                 namespace v1 {{ struct Date {{ int d; }}; }}\n}}\n"
            ),
            keep,
            both,
        ),
        // `inline` from a macro, inside another namespace, around one, and between two.
        (
            "inline-by-macro",
            &v1,
            format!(
                "#define INLINE inline\n{}",
                root(format!("INLINE namespace v1 {date}\nnamespace v1 {rec}"))
            ),
            "",
            "0",
        ),
        (
            "inline-inside",
            &w_v1,
            root(format!(
                "namespace w {{ inline namespace v1 {date} }}\nnamespace w {{ namespace v1 {rec} }}"
            )),
            "",
            "0",
        ),
        (
            "inline-around",
            &v1_w,
            root(format!(
                "inline namespace v1 {{ namespace w {date} }}\nnamespace v1 {{ namespace w {rec} }}"
            )),
            "",
            "0",
        ),
        (
            "inline-between",
            &a_v1_w,
            root(format!("namespace a::inline v1::w {date}\nnamespace a::v1::w {rec}")),
            "",
            "0",
        ),
        (
            "inline-unnamed",
            &unnamed,
            root(format!("inline namespace {{ int U::f() {{ return 3; }} }}\nnamespace {rec}")),
            "",
            "0",
        ),
    ] {
        let ran = beside_other(tag, dep, &body, policy, uses);
        let patch = ran.patch();
        assert!(patch.contains("+namespace acme { struct Other"), "{tag}: {}", ran.out);
        assert!(patch.contains("acme::two()"), "{tag}: {patch}");
        assert!(!patch.contains("+++ h.h"), "{tag}: {patch}");
    }
}

/// NOT COVERED: an attribute that only the opening that stays is written with. The records
/// do not say that an opening has one, so the cuts go around it, and the moved side opens
/// the namespace without the attribute. The judge refuses that image, and nothing is
/// published, not even the other header. Where the cuts are inside that opening, the map
/// refuses to write it again: `h.h` stays, and the other header moves. With the attribute
/// on both openings the class moves.
#[test]
fn limit_an_attribute_on_the_opening_that_stays_loses_the_other_movers() {
    let _back_out = one_pass::back_out_by_compiler();
    let dep = "#pragma once\nnamespace legacy { namespace [[deprecated]] v1 { struct Date { int d; }; } }\n";
    for (tag, second, moves) in
        [("attribute", "", false), ("attribute-both", "[[deprecated]] ", true)]
    {
        let body = format!(
            "namespace legacy {{\nnamespace [[deprecated]] v1 {{ struct Date; }}\n\
             namespace {second}v1 {{ struct Rec {{ int v; }}; }}\n}}\n"
        );
        let ran = beside_other(tag, dep, &body, "", "0");
        let stop = get_str(&ran.summary, "stop_reason");
        assert_eq!(stop, Some(if moves { "refusal_free" } else { "base_verified" }), "{tag}");
        assert_eq!(ran.patch().contains("+++ h.h"), moves, "{tag}: {}", ran.out);
        assert_eq!(ran.patch().contains("acme::two()"), moves, "{tag}: {}", ran.out);
        if !moves {
            let first = first_rejection(&ran.summary);
            assert!(first.iter().any(|row| row.contains("finding: Added")), "{first:?}");
        }
    }
}

/// A macro writes the head of the root and of a nested namespace. No cut can go before
/// that one, whose name and brace are not in the file: the cut stays at the class.
#[test]
fn a_nested_opening_that_a_macro_writes_keeps_the_cut_at_the_first_mover() {
    let header = "#pragma once\n#define OPEN namespace legacy {\n#define NS(n) namespace n {\nOPEN\n\
                  NS(proj) struct Rec { legacy::vend::Date *d; int v; }; }\n\
                  namespace vend { struct Date; }\n}\n";
    let moved = "NS(proj) }} namespace acme { namespace proj { struct Rec { legacy::vend::Date *d; int v; }; }";
    let around = AROUND.trim_matches(['+', '\n']);
    Shape { tag: "macro-nested", dep: DATE, header, main: USE, more: &[] }.becomes(
        &[moved, around],
        |image| {
            assert!(!image.declares("acme", "vend") && image.declares("acme", "proj"));
        },
    );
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
/// and the run refused it. An alias is written by the same rule (WP-1036), and the
/// first image is published. With the empty part the alias named that part; with
/// its target not written, the first image did not parse, and the alias stayed.
#[test]
fn moved_text_that_named_the_empty_part_is_judged() {
    let _back_out = one_pass::back_out_by_compiler();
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
    let own = "namespace proj { namespace v = ::legacy::vend; struct Rec { v::Date *d; int v; }; }";
    let shape = Shape { tag: "alias", dep: DATE, header: &text, main: USE, more: &[] };
    shape.becomes(&["namespace acme {", around, own], |image| {
        assert!(!image.declares("acme", "vend") && image.declares("acme::proj", "v"));
    });
    for compiler in &compilers("an alias of the empty part") {
        let ran = shape.run(compiler, "c++20");
        let stays = rows(control(&ran.summary), "stays");
        assert!(stays.is_empty(), "{}: no image is refused: {stays:?}", ran.at);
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
