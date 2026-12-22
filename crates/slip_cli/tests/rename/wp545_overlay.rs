//! The transform and independent verification must agree on the same bytes.
//! Start with the real map and edit set of a rename, then vary the other
//! edits without asking the rename transform to generate them.

use super::super::{Declared, EditSet, Piece, common, edit_set};
use super::{State, Tree, Value, field, path, rename, report, result, rows, text, verify_check};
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
        assert_eq!(out.code(), Some(0), "{out:?}");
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
        assert!(bytes.starts_with(b"/*gap*/"));
        self.set.files.push(FileRef {
            path: path(self.tree, file).into_bytes(),
            size: bytes.len() as u64,
            content: content_digest(&bytes),
        });
        let mut edit = self.set.edits[0].clone();
        edit.file = 1;
        edit.lo = 0;
        edit.hi = 7;
        edit.pieces = vec![Piece::Literal(replacement.as_bytes().to_vec())];
        self.set.edits.push(edit);
    }

    fn check(mut self, reason: Option<&str>, uncovered: &[&str]) -> Value {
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
            args.extend(["--declared", "none.decl"]);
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
        check
    }
}

fn inputs(t: &Tree, preamble: &str, gap: &str) {
    t.write(GOOD, &format!("{preamble}\nint f(int x) {{ return x + 1; }}\n"));
    t.write(BAD, gap);
    t.write(HEADER, "/*gap*/\n");
    t.db(&[GOOD, BAD]);
}

fn header_change(t: &Tree) -> Pair<'_> {
    let mut pair = Pair::prepare(t, &[BAD]);
    pair.other(HEADER, "/*ok!*/");
    pair
}

#[test]
fn wp545_overlay_entry_with_identical_bytes_is_not_an_uncovered_edit() {
    let t = Tree::new("wp545-same");
    inputs(&t, "", GAP);
    let mut pair = Pair::prepare(&t, &[BAD]);
    pair.set.edits[0].pieces = vec![Piece::Literal(b"f".to_vec())];
    pair.other(HEADER, "/*gap*/");
    fs::write(t.path("none.decl"), Declared::none().to_bytes()).unwrap();
    pair.check(None, &[]);
}

#[test]
fn wp545_check_post_only_read_of_parsed_reader_covers_gap_input() {
    let t = Tree::new("wp545-check-post");
    inputs(&t, "/*inc*/", GAP);
    let mut pair = header_change(&t);
    pair.clone().check(Some("uncovered_edit"), &[HEADER]);
    pair.prefix("/*inc*/", INCLUDE);
    pair.check(None, &[]);
}

#[test]
fn wp545_check_and_verify_agree_when_post_parses() {
    let t = Tree::new("wp545-post-parses");
    inputs(&t, "/*inc*/", GAP);
    let mut pair = header_change(&t);
    pair.prefix("/*inc*/", INCLUDE);
    pair.check(None, &[]);
}

#[test]
fn wp545_check_and_verify_agree_when_post_fails() {
    let t = Tree::new("wp545-post-fails");
    inputs(&t, "/*inc*/", GAP);
    let mut pair = header_change(&t);
    pair.prefix("/*inc*/", "#include \"only.h\"\nmissing_type2 oops;");
    pair.check(Some("uncovered_edit"), &[GOOD, HEADER]);
}

#[test]
fn wp545_map_read_control_post_parses() {
    let t = Tree::new("wp545-map-post-parses");
    inputs(&t, "/*inc*/\n#include \"only.h\"", GAP);
    let mut pair = header_change(&t);
    pair.prefix("/*inc*/", "/*ok*/ ");
    pair.check(None, &[]);
}

#[test]
fn wp545_map_read_of_a_reader_whose_post_fails_does_not_discharge() {
    let t = Tree::new("wp545-map-post-fails");
    inputs(&t, "/*inc*/\n#include \"only.h\"", GAP);
    let mut pair = header_change(&t);
    pair.prefix("/*inc*/", "missing_type2 oops;");
    pair.check(Some("uncovered_edit"), &[GOOD, HEADER]);
}

#[test]
fn wp545_removed_include_leaves_the_edited_header_uncovered() {
    let t = Tree::new("wp545-removed-include");
    inputs(&t, INCLUDE, GAP);
    let mut pair = header_change(&t);
    pair.prefix(INCLUDE, "/*removed*/");
    pair.check(Some("uncovered_edit"), &[HEADER]);
}

#[test]
fn wp545_uncovered_edit_read_by_path() {
    let t = Tree::new("wp545-uncovered");
    inputs(&t, "", GAP);
    header_change(&t).check(Some("uncovered_edit"), &[HEADER]);
}

#[test]
fn wp545_uncovered_edit_read_through_a_hard_link() {
    let t = Tree::new("wp545-uncovered-link");
    inputs(&t, "", &GAP.replace("only.h", "alias.h"));
    fs::hard_link(t.path(HEADER), t.path("src/alias.h")).unwrap();
    header_change(&t).check(Some("uncovered_edit"), &[HEADER]);
}

#[test]
fn wp545_uncovered_edit_read_through_a_symlink() {
    let t = Tree::new("wp545-uncovered-symlink");
    inputs(&t, "", &GAP.replace("only.h", "alias.h"));
    std::os::unix::fs::symlink("only.h", t.path("src/alias.h")).unwrap();
    header_change(&t).check(Some("uncovered_edit"), &[HEADER]);
}

#[test]
fn wp545_uncovered_edit_read_through_parent_directory() {
    let t = Tree::new("wp545-uncovered-parent");
    inputs(&t, "", &GAP.replace("only.h", "sub/../only.h"));
    fs::create_dir(t.path("src/sub")).unwrap();
    header_change(&t).check(Some("uncovered_edit"), &[HEADER]);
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
    header_change(&t).check(Some("uncovered_edit"), &[HEADER]);
}

#[test]
fn wp545_missing_include_before_the_edit_withholds_the_allowance() {
    let t = Tree::new("wp545-unreached");
    inputs(&t, "", &format!("#include \"missing.h\"\n{GAP}"));
    let report = header_change(&t).check(Some("uncovered_edit"), &[HEADER]);
    let gap = rows(&report, "acceptance.observers")
        .iter()
        .find(|r| text(r, "state") == "unparsed")
        .unwrap();
    assert!(text(gap, "diagnostic").contains("missing.h"), "{gap:?}");
}

#[test]
fn wp545_a_file_no_reader_opens_is_uncovered() {
    let t = Tree::new("wp545-unread");
    inputs(&t, "", "missing_type broken;\n");
    header_change(&t).check(Some("uncovered_edit"), &[HEADER]);
}

#[test]
fn wp545_one_uncovered_edit_withdraws_every_named_allowance() {
    let t = Tree::new("wp545-uncovered-two");
    inputs(&t, "", GAP);
    t.write(EXTRA, "missing_type other;\n");
    t.db(&[GOOD, BAD, EXTRA]);
    let mut pair = Pair::prepare(&t, &[BAD, EXTRA]);
    pair.other(HEADER, "/*ok!*/");
    pair.check(Some("uncovered_edit"), &[HEADER]);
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
    let report = pair.check(Some("main_edited"), &[BAD]);
    assert_eq!(field(&report, "observers.verified").as_u64(), Some(2));
}

#[test]
fn wp545_hard_link_of_a_covered_header_is_an_edited_main() {
    let t = Tree::new("wp545-edited-main-link");
    inputs(&t, "#define OK\n#include \"only.h\"", "");
    t.write(HEADER, "/*gap*/\n#ifndef OK\nmissing_type broken;\n#endif\n");
    fs::remove_file(t.path(BAD)).unwrap();
    fs::hard_link(t.path(HEADER), t.path(BAD)).unwrap();
    let report = header_change(&t).check(Some("main_edited"), &[HEADER]);
    assert_eq!(field(&report, "observers.verified").as_u64(), Some(1));
}

#[path = "zz_review_wp545_r5.rs"]
mod zz_r5;
