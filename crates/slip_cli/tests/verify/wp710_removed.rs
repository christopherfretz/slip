//! WP-710: an edit that takes away or writes what decides a directive turns it
//! (`spec/verify.md` §2.1 rule (2)), though the after image may have no
//! definition left that the edit wrote. In every row the program gives 94 in
//! one image and 9 in the other: `__builtin_LINE()` behind another `#line`.
//! What `slip verify` does not see is in `wp710_limits`.

use std::collections::BTreeSet;

use slip_exec::store::Object;
use slip_model::overlay::{Content, Overlay, OverlayFile, OverlaySpan};

use super::{Access, Digest, Fixture, Store, VerdictKind, declare, image, real_path};

const CAUSE: &str = "ownership/skipped-group-reads-owned-macro";

/// A row: its name, an owned header with the change to it (`{-` removed `-}`,
/// `{+` written `+}`), the condition that the change turns, and the same
/// reading with one outcome in both images. Where the change writes in the
/// condition itself, only the owned header has it.
type Row = (&'static str, &'static str, &'static str, &'static str);

const IFDEF: &str = "#ifdef OWN_K";
const STAYS: &str = "#if defined OWN_K || 1";
const PUSHED: &str = "#define OWN_K\n#pragma push_macro(\"OWN_K\")\n#undef OWN_K\n";

const ROWS: &[Row] = &[
    ("end", "#define OWN_K 7{- - 7-}\n", "#if OWN_K", "#if OWN_K || 1"),
    ("body", "#define OWN_B {-0-}{+1+}\n#define OWN_K OWN_B\n", "#if OWN_K", "#if OWN_K || 1"),
    (
        "body-gains",
        "#define OWN_B 1\n#define OWN_K {-1-}{+OWN_B+}\n#undef OWN_B\n#define OWN_B 0\n",
        "#if OWN_K",
        "#if OWN_K || 1",
    ),
    (
        "body-loses",
        "#define OWN_B 1\n#define OWN_K {-OWN_B-}{+1+}\n#undef OWN_B\n#define OWN_B 0\n",
        "#if OWN_K",
        "#if OWN_K || 1",
    ),
    ("body-call", "#define OWN_K{- -}{+()+} 1\n", "#if OWN_K", "#if OWN_K || 1"),
    (
        "body-popped",
        "#define OWN_K {-0-}{+1+}\n#pragma push_macro(\"OWN_K\")\n#undef OWN_K\n\
         #define OWN_K 2\n#pragma pop_macro(\"OWN_K\")\n",
        "#if OWN_K",
        "#if OWN_K || 1",
    ),
    (
        "body-names-file",
        "#define OWN_H \"own/CASE/{-on-}{+off+}.h\"\n",
        "#include OWN_H\n#ifdef OWN_K",
        "#ifdef OWN_H",
    ),
    ("line", "{-#define OWN_K\n-}", IFDEF, STAYS),
    ("comment", "{+/*+}\n#define OWN_K\n{+*/+}\n", IFDEF, STAYS),
    ("line-comment", "{+//+}#define OWN_K\n", IFDEF, STAYS),
    ("splice", "// It{+ \\+}\n#define OWN_K\n", IFDEF, STAYS),
    ("join", "//{-\n-}#define OWN_K\n", IFDEF, STAYS),
    ("undef", "#define OWN_K\n{-#undef OWN_K\n-}", IFDEF, STAYS),
    (
        "undef-older",
        "#define OWN_K 1\n#undef OWN_K\n#define OWN_K 0\n{-#undef OWN_K\n-}",
        IFDEF,
        STAYS,
    ),
    ("undef-written", "#define OWN_K\n{+#undef OWN_K\n+}", IFDEF, STAYS),
    ("digraph", "#define OWN_K\n{+%:undef OWN_K\n+}", IFDEF, STAYS),
    ("pop", "{+#pragma pop_macro(\"OWN_K\")\n+}", IFDEF, STAYS),
    ("pragma-pop", "{+_Pragma(\"pop_macro(\\\"OWN_K\\\")\")\n+}", IFDEF, STAYS),
    ("pop-removed", "{-_Pragma(\"pop_macro(\\\"OWN_K\\\")\")\n-}", IFDEF, STAYS),
    ("include-undefs", "#define OWN_K\n{+#include \"off.h\"\n+}", IFDEF, STAYS),
    ("include-renamed", "#include \"{-on-}{+off+}.h\"\n", IFDEF, STAYS),
    ("include-removed", "{-#include \"on.h\"\n-}", IFDEF, STAYS),
    (
        "counter",
        "const int size = sizeof({-0-}{+__COUNTER__+});\n",
        "#if __COUNTER__",
        "#if __COUNTER__ || 1",
    ),
    (
        "include-level",
        "{+#include \"../GROUP\"\n+}",
        "#if __INCLUDE_LEVEL__ > 1",
        "#if __INCLUDE_LEVEL__ || 1",
    ),
];

/// Neither condition reads a name that owned text defines.
const WRITTEN: &[Row] = &[
    ("number", "", "#if {-0-}{+1+}", "#if {-2-}{+1+}"),
    ("name", "", "#if{-def-}{+ndef+} OWN_NONE", "#if{-ndef-}{+ !defined+} OWN_NONE"),
];

/// The two images of a marked text, and the places of its edits.
pub(super) fn marked(text: &str) -> (String, String, Vec<OverlaySpan>) {
    let (mut pre, mut post, mut spans) = (String::new(), String::new(), Vec::<OverlaySpan>::new());
    let mut rest = text;
    while let Some(at) = rest.find("{-").into_iter().chain(rest.find("{+")).min() {
        pre.push_str(&rest[..at]);
        post.push_str(&rest[..at]);
        let removed = rest[at..].starts_with("{-");
        let end = if removed { "-}" } else { "+}" };
        let len = rest[at + 2..].find(end).unwrap();
        let body = &rest[at + 2..at + 2 + len];
        let (pre_lo, post_lo) = (pre.len() as u64, post.len() as u64);
        if removed { &mut pre } else { &mut post }.push_str(body);
        let (pre_hi, post_hi) = (pre.len() as u64, post.len() as u64);
        match spans.last_mut() {
            Some(last) if (last.pre_hi, last.post_hi) == (pre_lo, post_lo) => {
                (last.pre_hi, last.post_hi) = (pre_hi, post_hi);
            }
            _ => spans.push(OverlaySpan { pre_lo, pre_hi, post_lo, post_hi }),
        }
        rest = &rest[at + 4 + len..];
    }
    pre.push_str(rest);
    post.push_str(rest);
    (pre, post, spans)
}

/// The rows in two plans: `slip declare` reads at most 64 units.
const HALVES: [std::ops::Range<usize>; 2] = [0..ROWS.len() / 2, ROWS.len() / 2..ROWS.len()];

/// The rows whose reader `slip verify` does not accept, those with the group in
/// a read-only header and those with it in an owned one, and the same of the
/// twins with one outcome. Each reader is a unit of one plan.
fn refused(rows: &[Row], std: &str, overlay: bool, world: &[&str]) -> BTreeSet<String> {
    let f = Fixture::new(&format!("wp710-removed-{}-{std}-{overlay}-{}", rows[0].0, world.len()));
    let dir = Fixture::text(&f.path("s"));
    let (mut entries, mut files) = (Vec::new(), Vec::new());
    let store = Store::open(&f.path("store"), Access::Shared).unwrap();
    f.both("dep/none.h", "");
    for &(name, hook, turns, stays) in rows {
        for (place, cond) in
            [("dep", turns), ("own", turns), ("dep-stays", stays), ("own-stays", stays)]
        {
            if place.starts_with("dep") && cond.contains("{-") {
                continue;
            }
            let case = format!("{name}-{place}");
            let group = format!("{}/{case}/group.h", &place[..3]);
            let pushed = if name.starts_with('p') { PUSHED } else { "" };
            let text = format!(
                "#pragma once\n{pushed}{}namespace {{-old-}}{{+fresh+}} {{ struct T; }}\n",
                hook.replace("GROUP", &format!("../{group}")).replace("CASE", &case)
            );
            f.both(&format!("own/{case}/on.h"), "#define OWN_K\n");
            f.both(&format!("own/{case}/off.h"), "#undef OWN_K\n");
            let read = format!(
                "#pragma once\n{cond}\n#line 90\n#else\n#line 7\n#endif\n\
                 inline int l(int v = __builtin_LINE()) {{ return v; }}\n\
                 inline int z() {{ return l(); }}\n"
            );
            f.both(
                &format!("{case}.cpp"),
                &format!(
                    "#include \"own/{case}/hook.h\"\n#include \"{group}\"\n\
                     int main() {{ return z(); }}\n"
                ),
            );
            entries.push(format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{case}.cpp\", \
                 \"command\": \"clang++ -std={std} -I. -c {case}.cpp\"}}"
            ));
            let content = |text: &str| Content {
                size: text.len() as u64,
                content: slip_model::hash::content_digest(text.as_bytes()),
            };
            for (file, text) in [(format!("own/{case}/hook.h"), &text), (group, &read)] {
                let (pre, post, spans) = marked(text);
                f.write(&format!("s/{file}"), &pre);
                f.write(&format!("post/{file}"), &post);
                if spans.is_empty() {
                    continue;
                }
                store.publish_blob(post.as_bytes()).unwrap();
                files.push(OverlayFile {
                    path: real_path(&f, &format!("s/{file}")),
                    pre: content(&pre),
                    post: content(&post),
                    spans,
                });
            }
        }
    }
    f.write("cdb.json", &format!("[{}]", entries.join(",")));
    f.write("t.txt", "relocate old => :: fresh\n");
    let plan = f.parse_with(world);
    let mut roots = Vec::new();
    let mut args = image(&f, &mut roots);
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let written = Overlay {
        edits: Digest([0; 32]),
        files,
        spellings: Vec::new(),
        heads: Vec::new(),
        spelling_roles: Vec::new(),
        residue: Vec::new(),
    };
    let id = store.publish_object(Object::Overlay, &written.to_bytes()).unwrap().to_string();
    if overlay {
        args = vec!["--overlay", &id];
    }
    let mut declared = args.clone();
    declared.extend(["--owned", "s", "--readonly", "s/dep"]);
    let out = declare(&f, &plan, "t.txt", &declared);
    assert_eq!(out.code(), Some(0), "{out:?}");
    args.extend(["--declared", "d.decl"]);
    let (out, _) = f.verify_report(&plan, &args);
    let mut refused = BTreeSet::new();
    for (observer, main) in f.observers(&plan) {
        let verdict = f.shard(&plan, "verify", 0, &observer).0.verdict.unwrap();
        if verdict.kind != VerdictKind::Verified {
            let name = main.rsplit('/').next().unwrap();
            refused.insert(name.strip_suffix(".cpp").unwrap().to_owned());
        }
    }
    // For this cause and no other.
    let causes: Vec<&str> = out.stdout.lines().filter(|l| l.starts_with("cause ")).collect();
    let all = format!(" observers {} ", refused.len());
    assert!(!causes.is_empty() && causes.iter().all(|l| l.contains(CAUSE)), "{out:?}");
    assert!(causes.len() == 1 && causes[0].contains(&all), "{out:?}");
    refused
}

fn all_turned(std: &str) {
    let worlds = [&[][..], &["--open-world"]];
    for rows in HALVES.map(|half| &ROWS[half]) {
        let turned = rows.iter().flat_map(|r| ["dep", "own"].map(|p| format!("{}-{p}", r.0)));
        let turned: BTreeSet<String> = turned.collect();
        for overlay in [false, true] {
            for world in worlds {
                let refused = refused(rows, std, overlay, world);
                assert_eq!(refused, turned, "{std} overlay {overlay} {world:?}");
            }
        }
    }
}

#[test]
fn a_directive_turns_when_what_decides_it_is_taken_away_or_written_cxx17() {
    all_turned("c++17");
}

#[test]
fn a_directive_turns_when_what_decides_it_is_taken_away_or_written_cxx23() {
    all_turned("c++23");
}

/// The change writes the condition itself, in an owned header.
#[test]
fn a_condition_that_the_change_itself_writes_turns() {
    let turned = BTreeSet::from(["name-own", "number-own"].map(String::from));
    for std in ["c++17", "c++20", "c++23"] {
        for overlay in [false, true] {
            for world in [&[][..], &["--open-world"]] {
                let refused = refused(WRITTEN, std, overlay, world);
                assert_eq!(refused, turned, "{std} overlay {overlay} {world:?}");
            }
        }
    }
}
