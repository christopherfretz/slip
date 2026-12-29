//! The gap of a printed macro argument (`spec/model.md` §8.11): the first
//! place where one of its tokens starts exactly where the token before it ends.
//!
//! In a source, `«…»` is the edited name of the site and `¦` the place where the test
//! expects the gap.

use slip_digest::relax_str::{MarkableEdit, stringised_arg_hops};
use slip_digest::{
    Detail, Input, Options, ReadOnly, Relax, RelaxSide, RelaxTables, digest_relaxed,
};
use slip_kiln::kiln::source::FileId;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::keys::RuleTable;
use slip_model::relaxed::{Gap, text_digest};

const HEAD: &str = "\
namespace legacy { enum { val }; int one(); int two(int); template <class T> int of(); struct S {}; }
using namespace legacy;
void say(const char *, int);
#define SAID(x) say(#x, x)
#define F(y) say(#y, y)
#define E(x) F(x)
";

/// The files without their marks, the edited ranges and the expected gap.
struct Case {
    files: Vec<(String, String)>,
    edits: Vec<(String, u64, u64)>,
    gap: Option<Gap>,
}

fn case(files: &[(&str, &str)]) -> Case {
    let mut c = Case { files: Vec::new(), edits: Vec::new(), gap: None };
    for (path, marked) in files {
        let mut text = String::new();
        let mut open = None;
        for ch in marked.chars() {
            let at = text.len() as u64;
            match ch {
                '«' => open = Some(at),
                '»' => c.edits.push(((*path).to_owned(), open.take().expect("a « before"), at)),
                '¦' => {
                    let gap = Gap { path: path.as_bytes().to_vec(), offset: at };
                    assert!(c.gap.replace(gap).is_none(), "one gap");
                }
                _ => text.push(ch),
            }
        }
        c.files.push(((*path).to_owned(), text));
    }
    c
}

/// What one parse says of the string sites: per site its text and its gap, the white
/// space inside its marked runs, and the spellings of the tokens that the front end recorded for `printed`.
struct Seen {
    sites: Vec<(Option<Digest>, Option<Gap>)>,
    spaces: Vec<Vec<(u64, u64)>>,
    tokens: Vec<Vec<Vec<u8>>>,
}

fn see(
    files: &[(String, String)],
    defines: &[&str],
    edits: &[(String, u64, u64)],
    side: RelaxSide,
    printed: &str,
) -> Seen {
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let snippet = Snippet { files: &files, main: files[0].0, include: &[""], std: "c++20" };
    // The range of the other side holds nothing, so a wrong side finds no site.
    let edits: Vec<MarkableEdit> = edits
        .iter()
        .enumerate()
        .map(|(claim, (file, lo, hi))| {
            let (pre, post) = match side {
                RelaxSide::Pre => ((*lo, *hi), (0, 1)),
                RelaxSide::Post => ((0, 1), (*lo, *hi)),
            };
            MarkableEdit {
                claim_id: claim as u64,
                file: file.as_bytes().to_vec(),
                pre_lo: pre.0,
                pre_hi: pre.1,
                post_lo: post.0,
                post_hi: post.1,
                key: Digest([7; 32]),
            }
        })
        .collect();
    let extra = Extra { defines, ..Extra::default() };
    parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "{}\n{files:?}", p.diagnostics);
        // As `map::with_input` has it: a buffer that is no file has its name in angle
        // brackets for a path.
        let path =
            |f: FileId| p.path(f).unwrap_or_else(|| p.unit().sm().file_name(f)).as_bytes().to_vec();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let rules = RuleTable::empty();
        let options = Options {
            rules: &rules,
            read_only: ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
            symbols: None,
        };
        let tables = RelaxTables::from_unit(p.unit());
        let relax = Relax::for_strings(tables, side, &edits);
        let out = digest_relaxed(&input, &options, &[], relax);
        let tokens = stringised_arg_hops(p.unit(), printed.as_bytes());
        let sites = out.relaxed.iter().flat_map(|u| &u.sites);
        Seen {
            spaces: sites.map(|s| s.spaces.clone()).collect(),
            sites: out
                .relaxed
                .iter()
                .flat_map(|u| &u.sites)
                .map(|s| (s.text, s.gap.clone()))
                .collect(),
            tokens: tokens
                .into_iter()
                .map(|(_, toks)| toks.into_iter().map(|t| t.spelling).collect())
                .collect(),
        }
    })
    .unwrap_or_else(|e| panic!("does not parse: {e}\n{files:?}"))
}

/// The one site of `files` prints `printed` and has the gap that `¦` marks, on
/// both sides. If there is one, the source with one space there parses, prints
/// `spaced`, and prints it from the same tokens.
fn check(files: &[(&str, &str)], defines: &[&str], printed: &str, spaced: Option<&str>) {
    let c = case(files);
    let text = |t: &str| Some(text_digest(t.as_bytes()));
    let mut tokens = Vec::new();
    for side in [RelaxSide::Pre, RelaxSide::Post] {
        let seen = see(&c.files, defines, &c.edits, side, printed);
        assert_eq!(seen.sites, [(text(printed), c.gap.clone())], "{side:?}: {:?}", c.files);
        tokens = seen.tokens;
    }
    assert_eq!(c.gap.is_some(), spaced.is_some(), "a gap has a text with the space");
    let (Some(gap), Some(spaced)) = (c.gap, spaced) else { return };
    let mut files = c.files;
    let (_, source) = files.iter_mut().find(|(p, _)| p.as_bytes() == gap.path).expect("its file");
    source.insert(usize::try_from(gap.offset).unwrap(), ' ');
    let moved = |at: u64| at + u64::from(at >= gap.offset);
    let edits: Vec<_> = c
        .edits
        .iter()
        .map(|(file, lo, hi)| {
            let here = file.as_bytes() == gap.path;
            // An end at the gap stays before the space.
            let hi = if here && *hi > gap.offset { hi + 1 } else { *hi };
            (file.clone(), if here { moved(*lo) } else { *lo }, hi)
        })
        .collect();
    let seen = see(&files, defines, &edits, RelaxSide::Pre, spaced);
    let texts: Vec<_> = seen.sites.iter().map(|(t, _)| *t).collect();
    assert_eq!(texts, [text(spaced)], "with the space: {files:?}");
    assert_eq!(seen.tokens, tokens, "a space at the gap changed a token");
    assert!(!tokens.is_empty() && tokens[0].len() > 1, "{tokens:?}");
}

fn main_only(use_: &str, printed: &str, spaced: Option<&str>) {
    let text = format!("{HEAD}{use_}\n");
    check(&[("main.cpp", &text)], &[], printed, spaced);
}

#[test]
fn wp891_the_first_two_tokens_that_touch_are_the_gap() {
    let one = "legacy::one()";
    main_only("void f() { SAID(«legacy¦::one»()); }", one, Some("legacy ::one()"));
    // White space and a comment before the argument are not part of it.
    main_only("void f() { SAID( /**/ «legacy¦::one»()); }", one, Some("legacy ::one()"));
    // The image can start with `::`.
    main_only(
        "void f() { SAID(«::¦legacy::one»()); }",
        "::legacy::one()",
        Some(":: legacy::one()"),
    );
    // The first place that touches need not be in the edited name.
    main_only(
        "void f() { SAID(-¦1 + «legacy::one»()); }",
        "-1 + legacy::one()",
        Some("- 1 + legacy::one()"),
    );
    main_only(
        "void f() { SAID(«legacy :: one»¦()); }",
        "legacy :: one()",
        Some("legacy :: one ()"),
    );
}

/// Both tokens around the gap keep their spelling, where a longer or a shorter token
/// is close: `<::`, `>>`, a literal beside a name.
#[test]
fn wp891_a_space_at_the_gap_changes_no_token() {
    main_only(
        "void f() { SAID(of¦<::legacy::S>() + «legacy::one»()); }",
        "of<::legacy::S>() + legacy::one()",
        Some("of <::legacy::S>() + legacy::one()"),
    );
    main_only(
        "void f() { SAID(of <¦::legacy::S>() + «legacy::one»()); }",
        "of <::legacy::S>() + legacy::one()",
        Some("of < ::legacy::S>() + legacy::one()"),
    );
    main_only(
        "void f() { SAID(8 >>¦+1 + «legacy::one»()); }",
        "8 >>+1 + legacy::one()",
        Some("8 >> +1 + legacy::one()"),
    );
    main_only(
        "void f() { SAID(sizeof¦\"a\" + «legacy::one»()); }",
        "sizeof\"a\" + legacy::one()",
        Some("sizeof \"a\" + legacy::one()"),
    );
}

#[test]
fn wp891_an_argument_whose_tokens_never_touch_has_no_gap() {
    main_only("void f() { SAID(«val»); }", "val", None);
    main_only("void f() { SAID(«legacy :: val»); }", "legacy :: val", None);
    main_only("void f() { SAID(«legacy/**/:: val»); }", "legacy :: val", None);
    main_only("void f() { SAID(«legacy\\\n :: val»); }", "legacy :: val", None);
}

/// Tokens with nothing but a line splice between them print without a space, and yet
/// no space can stand between them in one line of the file. The front end's place of
/// the second token is the splice, so its bytes are not those of the text: there is
/// no string site (`spec/digest.md` §9), and so no gap.
#[test]
fn wp891_a_line_splice_between_two_tokens_gives_no_gap() {
    for use_ in
        ["one\\\n() + «legacy :: val»", "«legacy\\\n:: val»", "one\\\n\\\n() + «legacy::val»"]
    {
        let text = format!("{HEAD}void f() {{ SAID({use_}); }}\n");
        let c = case(&[("main.cpp", &text)]);
        let seen = see(&c.files, &[], &c.edits, RelaxSide::Pre, "");
        assert_eq!(seen.sites, [], "{text}");
    }
    // After a splice and a space the tokens are where the front end says.
    main_only(
        "void f() { SAID(one\\\n (¦) + «legacy::val»); }",
        "one () + legacy::val",
        Some("one ( ) + legacy::val"),
    );
}

/// The tokens are those that the front end recorded for the `#`, wherever a hop
/// took them from: the call, the body of a macro, or both.
#[test]
fn wp891_the_gap_is_where_the_tokens_are_written() {
    let (one, spaced) = ("legacy::one()", Some("legacy ::one()"));
    main_only("void f() { E(«legacy¦::one»()); }", one, spaced);
    main_only("#define ONE «legacy¦::one»()\nvoid f() { E(ONE); }", one, spaced);
    main_only("#define CALL() SAID(«legacy¦::one»())\nvoid f() { CALL(); }", one, spaced);
    // `legacy` is written at the call and `::` in the body: they do not touch.
    main_only(
        "#define IN(n) SAID(n::¦one())\nvoid f() { IN(«legacy»); }",
        one,
        Some("legacy:: one()"),
    );
    // A byte-order mark is part of the file, so the offsets count it.
    let marked = format!("\u{feff}{HEAD}void f() {{ SAID(«legacy¦::one»()); }}\n");
    check(&[("main.cpp", &marked)], &[], one, spaced);
    let header = "inline void g() { SAID(«legacy¦::one»()); }\n";
    let main = format!("{HEAD}#include \"a.h\"\n");
    check(&[("main.cpp", &main), ("a.h", header)], &[], one, spaced);
}

/// `1` ends at the offset of its file at which `+` starts in another: they print
/// without a space, and touch in no file.
#[test]
fn wp891_two_tokens_of_different_files_give_no_gap() {
    let (one, plus) = ("#define A 1\n", "#define P  +\n");
    assert_eq!(one.find('1').map(|at| at + 1), plus.find('+'));
    let main = format!(
        "{HEAD}#include \"a.h\"\n#include \"p.h\"\n#define ID(x) x\n\
         void f() {{ E(ID(A)ID(P)«val»); }}\n"
    );
    check(&[("main.cpp", &main), ("a.h", one), ("p.h", plus)], &[], "1+val", None);
}

/// No gap at a token that `##` made or that stands in no file.
#[test]
fn wp891_a_token_that_no_file_has_gives_no_gap() {
    let paste = "#define PASTE(a, b) a##b\n";
    main_only(
        &format!("{paste}void f() {{ E(PASTE(leg, acy)::¦«val»); }}"),
        "legacy::val",
        Some("legacy:: val"),
    );
    main_only(&format!("{paste}void f() {{ E(PASTE(leg, acy):: «val»); }}"), "legacy:: val", None);
    let text = format!("{HEAD}void f() {{ E(SUM + «val»); }}\n");
    check(&[("main.cpp", &text)], &["SUM=1+2"], "1+2 + val", None);
    let text = format!("{HEAD}void f() {{ E(SUM + «legacy¦::val»); }}\n");
    check(&[("main.cpp", &text)], &["SUM=1+2"], "1+2 + legacy::val", Some("1+2 + legacy ::val"));
}

/// Each site has the gap of its own argument, also where one file is read twice.
#[test]
fn wp891_each_site_has_its_own_gap() {
    let main = format!(
        "{HEAD}void f() {{ SAID(«legacy::one»()); SAID(«val»); SAID(«legacy::two»(1));\n\
         #include \"a.inc\"\n#include \"a.inc\"\n}}\n"
    );
    let c = case(&[("main.cpp", &main), ("a.inc", "SAID(«legacy¦::one»());\n")]);
    let seen = see(&c.files, &[], &c.edits, RelaxSide::Pre, "val");
    let main = &c.files[0].1;
    let at = |name: &str| {
        let use_ = main.rfind(name).expect("a use") + "legacy".len();
        Some(Gap { path: b"main.cpp".to_vec(), offset: use_ as u64 })
    };
    let gaps: Vec<_> = seen.sites.into_iter().map(|(_, gap)| gap).collect();
    assert_eq!(gaps, [at("legacy::one"), None, at("legacy::two"), c.gap.clone(), c.gap]);
}

/// WP-929 (`spec/digest.md` §9): the site has the white space inside each edited name,
/// by the tokens that follow in the name. That before a name and behind it is unmarked
/// content, and so are the tokens around the name.
#[test]
fn wp929_a_site_has_the_white_space_inside_each_name() {
    for (use_, printed, spaces) in [
        ("«legacy::one»()", "legacy::one()", &[][..]),
        ("«legacy ::one»()", "legacy ::one()", &[(0, 1)]),
        ("«legacy\n  ::one»()", "legacy ::one()", &[(0, 1)]),
        ("«legacy:: one»()", "legacy:: one()", &[(0, 0)]),
        ("«legacy :: one»()", "legacy :: one()", &[(0, 1), (0, 0)]),
        ("«:: legacy::one»()", ":: legacy::one()", &[(0, 2)]),
        ("1 + «legacy::one» ( )", "1 + legacy::one ( )", &[]),
        ("«legacy::one»() + «legacy ::val»", "legacy::one() + legacy ::val", &[(1, 1)]),
    ] {
        let c = case(&[("main.cpp", &format!("{HEAD}int v() {{ SAID({use_}); return 0; }}\n"))]);
        for side in [RelaxSide::Pre, RelaxSide::Post] {
            let seen = see(&c.files, &[], &c.edits, side, printed);
            let texts: Vec<_> = seen.sites.iter().map(|(text, _)| *text).collect();
            assert_eq!(texts, [Some(text_digest(printed.as_bytes()))], "{side:?}: {use_}");
            assert_eq!(seen.spaces, [spaces], "{side:?}: {use_}");
        }
    }
}
