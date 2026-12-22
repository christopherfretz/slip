//! The transform and independent verification must agree on the same bytes.
//! Start with the real map and edit set of a rename, then vary the other
//! edits without asking the rename transform to generate them.
//!
//! No reader states yet which edits its front end compiled (shard section
//! 16), so no changed file is covered: `src/a.cpp`, which holds the rename,
//! is in every list. When readers state it, a.cpp leaves the lists of the
//! cases where it parses after the edit. The cases that then become accepted
//! say so.
//!
//! The rule uses no input table of a gap (`Report::add_gap` takes none), so
//! one tree holds a gap for every way to reach a file. One fixture is one
//! prepared rename, and each case is another edit of it.

use super::super::{Declared, EditSet, Piece, common, edit_set};
use super::{
    Out, State, Tree, Value, field, path, rename, report, result, rows, text, verify_check,
};
use slip_model::FileRef;
use slip_model::hash::content_digest;
use slip_model::overlay::Overlay;
use std::fs;

const GOOD: &str = "src/a.cpp";
const BAD: &str = "src/bad.cpp";
const HEADER: &str = "src/only.h";
const EXTRA: &str = "src/other.cpp";
const INCLUDE: &str = "#include \"only.h\"";
const GAP: &str = "#include \"only.h\"\nmissing_type broken;\n";

#[derive(Clone)]
struct Pair<'a> {
    tree: &'a Tree,
    plan: String,
    set: EditSet,
    mains: Vec<String>,
}

impl<'a> Pair<'a> {
    fn prepare(t: &'a Tree, gaps: &[&str]) -> Self {
        let plan = t.plan("store");
        let mains: Vec<_> = gaps.iter().map(|name| path(t, name)).collect();
        let out = rename(t, &plan, &Self::args(&mains));
        assert_eq!(out.code(), Some(1), "{out:?}");
        let set = edit_set(t, "store", &out.id("edits"));
        assert_eq!(set.files.len(), 1);
        assert_eq!(set.edits.len(), 1);
        assert_eq!(set.files[0].path, path(t, GOOD).as_bytes());
        Self { tree: t, plan, set, mains }
    }

    fn args(mains: &[String]) -> Vec<&str> {
        mains.iter().flat_map(|name| ["--allow-unparsed", name.as_str()]).collect()
    }

    // Replace a leading comment or include in a.cpp. Leave the rename in place.
    fn prefix(&mut self, before: &str, after: &str) {
        assert!(self.tree.read(GOOD).starts_with(before));
        let mut edit = self.set.edits[0].clone();
        edit.lo = 0;
        edit.hi = before.len() as u64;
        edit.pieces = vec![Piece::Literal(after.as_bytes().to_vec())];
        self.set.edits.push(edit);
    }

    fn other(&mut self, file: &str, replacement: &str) {
        let bytes = fs::read(self.tree.path(file)).unwrap();
        let lo = String::from_utf8_lossy(&bytes).find("/*gap*/").unwrap() as u64;
        self.set.files.push(FileRef {
            path: path(self.tree, file).into_bytes(),
            size: bytes.len() as u64,
            content: content_digest(&bytes),
        });
        let mut edit = self.set.edits[0].clone();
        edit.file = 1;
        edit.lo = lo;
        edit.hi = lo + 7;
        edit.pieces = vec![Piece::Literal(replacement.as_bytes().to_vec())];
        self.set.edits.push(edit);
    }

    fn check(mut self, reason: Option<&str>, uncovered: &[&str]) -> (Value, Out) {
        let t = self.tree;
        self.set.edits.sort_by_key(|e| (e.file, e.lo, e.hi));
        self.set.validate().unwrap();
        fs::write(t.path("extra.edts"), self.set.to_bytes()).unwrap();
        let mut args = vec![
            "check",
            "--plan",
            &self.plan,
            "--round",
            "1",
            "--edits",
            "extra.edts",
            "--store",
            "store",
            "--report",
            "check.json",
        ];
        if t.path("none.decl").exists() {
            // The walk of the residue scan then takes no `.cpp`.
            args.extend(["--declared", "none.decl", "--residue-ext", "inl"]);
        }
        let names = Self::args(&self.mains);
        args.extend_from_slice(&names);
        let checked = t.slip(&args);
        assert_eq!(checked.code(), Some(i32::from(reason.is_some())), "{checked:?}");
        let stored = result(t, &checked);
        if t.path("none.decl").exists() {
            let ov = t.path(&format!("store/overlays/{}.ovly", checked.id("overlay")));
            let image = Overlay::from_bytes(&fs::read(ov).unwrap()).unwrap();
            assert_eq!(image.files.len(), 2);
            assert!(image.files.iter().all(|f| f.pre == f.post));
        }
        let expected: Vec<_> = uncovered.iter().map(|name| path(t, name).into_bytes()).collect();
        assert_eq!(stored.unverified_by_unparsed, expected);
        assert_eq!(stored.allow_unparsed, reason.is_none());
        assert_eq!(
            stored.state,
            if reason.is_some() { State::NotVerified } else { State::Verified }
        );
        let check = report(t, "check.json");
        verify_check(t, &self.plan, &checked, &names);
        let standalone = report(t, "standalone.json");
        assert_eq!(field(&check, "acceptance"), field(&standalone, "acceptance"));
        let paths = uncovered.iter().map(|name| Value::Str(path(t, name))).collect::<Vec<_>>();
        let wanted = (!paths.is_empty()).then_some(Value::Array(paths));
        assert_eq!(field(&check, "acceptance").get("unverified_by_unparsed"), wanted.as_ref());
        let state = if reason.is_some() { "unparsed" } else { "unparsed_allowed" };
        let gaps: Vec<_> = rows(&check, "acceptance.observers")
            .iter()
            .filter(|r| text(r, "state") == state)
            .collect();
        assert_eq!(gaps.len(), self.mains.len());
        for main in self.mains {
            let row = gaps.iter().find(|r| text(r, "main") == main).unwrap();
            if let Some(why) = reason {
                assert_eq!(text(row, "reason"), why);
            }
        }
        (check, checked)
    }
}

fn inputs(t: &Tree, preamble: &str, gap: &str) {
    t.write(GOOD, &format!("{preamble}\nint f(int x) {{ return x + 1; }}\n"));
    t.write(BAD, gap);
    t.write(HEADER, "/*gap*/\n");
    t.db(&[GOOD, BAD]);
}

/// Change only.h beside the rename, by a comment of the same length.
fn header_change<'a>(pair: &Pair<'a>) -> Pair<'a> {
    let mut pair = pair.clone();
    pair.other(HEADER, "/*ok!*/");
    pair
}

// spec/verify.md §7.4: an overlay entry with equal bytes is no edit. This is
// the accepted run with an allowance on both surfaces, and in `apply`. The
// residue scan (spec/edits.md §8.4) reads the main of an allowed gap.
#[test]
fn wp545_overlay_entry_with_identical_bytes_is_not_an_uncovered_edit() {
    let t = Tree::new("wp545-same");
    inputs(&t, "", &format!("{GAP}// f\n"));
    let mut pair = Pair::prepare(&t, &[BAD]);
    pair.set.edits[0].pieces = vec![Piece::Literal(b"f".to_vec())];
    pair.other(HEADER, "/*gap*/");
    fs::write(t.path("none.decl"), Declared::none().to_bytes()).unwrap();
    let bad = path(&t, BAD);
    let (report, checked) = pair.check(None, &[]);
    assert_eq!(text(&report, "acceptance.run"), "strict");
    assert_eq!(rows(&report, "acceptance.unparsed_allowed"), [Value::Str(bad.clone())]);
    let [limit] = rows(&report, "acceptance.limits") else { panic!("one named gap") };
    assert_eq!((text(limit, "limit"), text(limit, "main")), ("unparsed_allowed", &*bad));
    assert!(checked.value("residue:").unwrap().ends_with("; mentions 1"), "{checked:?}");
    let tier = checked.value("tier").unwrap();
    assert!(tier.starts_with("strict: strict 1, by_outcome 0, not_accepted 0"), "{tier}");
    let id = checked.id("result");
    let apply = t.slip(&["apply", "--result", &id, "--patch", "p.diff", "--store", "store"]);
    assert_eq!(apply.code(), Some(0), "{apply:?}");
    for out in [&checked, &apply] {
        assert!(out.stdout.contains(&format!("unparsed_allowed 1 {bad}")), "{out:?}");
        assert!(out.stdout.contains("not edited") && out.stdout.contains("not checked"));
    }
    assert!(apply.stdout.contains("missing_type"), "{apply:?}");
}

// spec/verify.md §7.4: the reader gains the include by an edit. No compared
// reader compiled the text that the header edit removes, now or later.
#[test]
fn wp545_post_only_reader_does_not_cover_removed_text() {
    let t = Tree::new("wp545-check-post");
    inputs(&t, "/*inc*/", GAP);
    let pair = header_change(&Pair::prepare(&t, &[BAD]));
    // No reader opens the header.
    pair.clone().check(Some("uncovered_edit"), &[GOOD, HEADER]);
    for include in [INCLUDE, "#include \"only.h\"\nmissing_type2 oops;"] {
        let mut pair = pair.clone();
        pair.prefix("/*inc*/", include);
        let (report, _) = pair.check(Some("uncovered_edit"), &[GOOD, HEADER]);
        let parses = u64::from(include == INCLUDE);
        assert_eq!(field(&report, "observers.verified").as_u64(), Some(parses));
        assert_eq!(field(&report, "observers.not_parsed").as_u64(), Some(1 - parses));
    }
}

// spec/verify.md §7.4: the reader compiled the header before the edits. The
// first case becomes accepted when readers state what they compiled. In the
// other two the header is read on one side only.
#[test]
fn wp545_reader_of_the_header_in_the_map() {
    const READS: &str = "/*inc*/\n#include \"only.h\"";
    let t = Tree::new("wp545-map-post");
    inputs(&t, READS, GAP);
    let pair = header_change(&Pair::prepare(&t, &[BAD]));
    for (before, after, parses) in [
        ("/*inc*/", "/*ok*/ ", 1),
        ("/*inc*/", "missing_type2 oops;", 0),
        (READS, "/*removed*/", 1),
    ] {
        let mut pair = pair.clone();
        pair.prefix(before, after);
        let (report, _) = pair.check(Some("uncovered_edit"), &[GOOD, HEADER]);
        assert_eq!(field(&report, "observers.verified").as_u64(), Some(parses), "{after}");
    }
}

// spec/verify.md §7.4: the reader only asks whether only.h exists. Its input
// table lists the file, with the post size and digest. The second edit is not
// C++: a reader that had compiled it would not parse.
#[test]
fn wp545_probe_only_reader_does_not_cover() {
    let t = Tree::new("wp545-consulted");
    inputs(&t, "#if __has_include(\"only.h\")\n#endif", GAP);
    let prepared = Pair::prepare(&t, &[BAD]);
    for text in ["int changed_only_for_the_gap = 1;", "this is not C++ ][;"] {
        let mut pair = prepared.clone();
        pair.other(HEADER, text);
        let (report, _) = pair.check(Some("uncovered_edit"), &[GOOD, HEADER]);
        assert_eq!(field(&report, "observers.verified").as_u64(), Some(1));
    }
}

// spec/verify.md §7.4: the reader enters only.h and skips the group of the edit.
#[test]
fn wp545_edit_in_a_group_no_reader_takes_does_not_cover() {
    let t = Tree::new("wp545-skipped");
    inputs(&t, INCLUDE, &format!("#define ONLY_GAP\n{GAP}"));
    t.write(HEADER, "#ifdef ONLY_GAP\n/*gap*/\n#endif\n");
    let mut pair = Pair::prepare(&t, &[BAD]);
    pair.other(HEADER, "int changed_only_for_the_gap = 1;");
    let (report, _) = pair.check(Some("uncovered_edit"), &[GOOD, HEADER]);
    assert_eq!(field(&report, "observers.verified").as_u64(), Some(1));
}

// spec/verify.md §7.4: however a gap reaches the edited file, or if it does
// not, the edit is uncovered and withdraws the allowance of every gap.
#[test]
fn wp545_uncovered_edit_withdraws_every_gap_however_it_is_read() {
    let t = Tree::new("wp545-uncovered");
    inputs(&t, "", GAP);
    fs::hard_link(t.path(HEADER), t.path("src/hard.h")).unwrap();
    std::os::unix::fs::symlink("only.h", t.path("src/soft.h")).unwrap();
    fs::create_dir(t.path("src/sub")).unwrap();
    let mut gaps = vec![BAD.to_owned()];
    for (name, text) in [
        ("hard", GAP.replace("only.h", "hard.h")),
        ("soft", GAP.replace("only.h", "soft.h")),
        ("parent", GAP.replace("only.h", "sub/../only.h")),
        ("unreached", format!("#include \"missing.h\"\n{GAP}")),
        ("unread", "missing_type broken;\n".to_owned()),
    ] {
        gaps.push(format!("src/{name}.cpp"));
        t.write(gaps.last().unwrap(), &text);
    }
    let gaps: Vec<_> = gaps.iter().map(String::as_str).collect();
    t.db(&[&[GOOD], &gaps[..]].concat());
    let pair = header_change(&Pair::prepare(&t, &gaps));
    let (report, _) = pair.check(Some("uncovered_edit"), &[GOOD, HEADER]);
    let main = path(&t, "src/unreached.cpp");
    let row = rows(&report, "acceptance.observers").iter().find(|r| text(r, "main") == main);
    assert!(text(row.unwrap(), "diagnostic").contains("missing.h"), "{row:?}");
}

#[test]
fn wp545_uncovered_edit_read_through_folded_spelling() {
    // test-scratch: never written: probe the volume only. Tree owns a private directory.
    if common::folding_volume("wp545_uncovered_edit_read_through_folded_spelling").is_none() {
        return;
    }
    let t = Tree::new_folding("wp545-uncovered-case");
    inputs(&t, "", &GAP.replace("only.h", "Only.h"));
    assert!(t.path("src/Only.h").exists());
    header_change(&Pair::prepare(&t, &[BAD])).check(Some("uncovered_edit"), &[GOOD, HEADER]);
}

#[test]
fn wp545_edited_main_cannot_borrow_a_second_configurations_verdict() {
    let t = Tree::new("wp545-edited-main");
    inputs(&t, "", "/*gap*/\n#ifndef OK\nmissing_type broken;\n#endif\n");
    let directory = t.root.to_str().unwrap();
    let commands = [(GOOD, ""), (BAD, ""), (BAD, "-DOK")]
        .map(|(file, flag)| format!(
            r#"{{"directory":"{directory}","file":"{file}","command":"clang++ -std=c++17 {flag} -c {file}"}}"#
        ));
    t.write("cdb.json", &format!("[{}]", commands.join(",")));
    let mut pair = Pair::prepare(&t, &[BAD]);
    pair.other(BAD, "/*ok!*/");
    let (report, _) = pair.check(Some("main_edited"), &[GOOD, BAD]);
    assert_eq!(field(&report, "observers.verified").as_u64(), Some(2));
}

// spec/verify.md §7.4: a.cpp reads the edited header, which is also the main
// of two gaps: by a hard link, and by a symlink, which the plan follows.
#[test]
fn wp545_links_to_an_edited_header_are_edited_mains() {
    let t = Tree::new("wp545-edited-main-link");
    inputs(&t, "#define OK\n#include \"only.h\"", "");
    t.write(HEADER, "/*gap*/\n#ifndef OK\nmissing_type broken;\n#endif\n");
    fs::remove_file(t.path(BAD)).unwrap();
    fs::hard_link(t.path(HEADER), t.path(BAD)).unwrap();
    std::os::unix::fs::symlink("only.h", t.path(EXTRA)).unwrap();
    t.db(&[GOOD, BAD, EXTRA]);
    let pair = header_change(&Pair::prepare(&t, &[BAD, HEADER]));
    let (report, _) = pair.check(Some("main_edited"), &[GOOD, HEADER]);
    assert_eq!(field(&report, "observers.verified").as_u64(), Some(1));
}
