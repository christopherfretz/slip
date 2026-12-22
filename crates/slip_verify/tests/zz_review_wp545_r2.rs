//! Review probes, WP-545 second round: arms of `MapCoverage` that the
//! permanent tests do not pin. Each passes at the reviewed head and fails
//! under the mutant named in its comment.
mod common;

use common::{Run, file, overlay};
use slip_model::Status;
use slip_verify::run::coverage::{ImageReads, MapCoverage};

/// Mutant: tree_changes drops `if !seen.insert(path) { return false; }`.
/// The gap's post reads two real files that both map to the subject
/// `/s/h.h`, one with other content. A parsed reader of `/s/h.h` must not
/// turn that ambiguous evidence into a usable allowance.
#[test]
fn zz_r2_ambiguous_subject_is_not_discharged_by_a_parsed_reader() {
    let run = Run::new(vec![], None);
    let main = b"/s/x.cpp".to_vec();
    let allowed = [main.clone()].into();
    let mut gap = run.unparsed(1, Status::Diagnosed, "x.cpp:1:1: unknown type");
    gap.inputs = Some(vec![file("/s/x.cpp", 1, 0x99), file("/s/h.h", 1, 0x11)]);
    let mut post = gap.clone();
    post.inputs =
        Some(vec![file("/p/x.cpp", 1, 0x99), file("/p/h.h", 1, 0x11), file("/s/h.h", 1, 0x22)]);
    let to_subject = |p: &[u8]| match p.strip_prefix(b"/p/") {
        Some(rest) => [&b"/s/"[..], rest].concat(),
        None => p.to_vec(),
    };
    let mut ok = run.verified(2);
    ok.inputs = Some(vec![file("/s/good.cpp", 1, 0x98), file("/s/h.h", 1, 0x11)]);
    let mut map = MapCoverage::default();
    map.observe(
        0,
        &main,
        &gap,
        &allowed,
        ImageReads::Tree { post: Some(&post), to_subject: &to_subject },
    );
    map.observe(
        1,
        b"/s/good.cpp",
        &ok,
        &allowed,
        ImageReads::Tree { post: Some(&ok), to_subject: &to_subject },
    );
    let c = map.finish();
    assert!(!c.covers(true), "{c:?}");
    assert!(!c.rows[&0].allowed, "{c:?}");
}

/// Mutant: parsed_post drops `&& post.outcome.status == Status::Ok`.
/// A reader whose post parse failed never discharges a gap's edit.
#[test]
fn zz_r2_failed_post_parse_does_not_discharge_a_gap_edit() {
    let run = Run::new(vec![], None);
    let image = overlay();
    let main = b"/s/bad.cpp".to_vec();
    let allowed = [main.clone()].into();
    let mut gap = run.unparsed(1, Status::Diagnosed, "bad.cpp:1:1: unknown type");
    gap.inputs = Some(vec![file("/s/bad.cpp", 1, 0x99), file("/s/b.h", 20, 0x52)]);
    let mut ok = run.verified(2);
    ok.inputs = Some(vec![file("/s/good.cpp", 1, 0x98)]);
    let mut map = MapCoverage::default();
    map.observe(0, &main, &gap, &allowed, ImageReads::Overlay { overlay: &image, post: None });
    map.observe(
        1,
        b"/s/good.cpp",
        &ok,
        &allowed,
        ImageReads::Overlay { overlay: &image, post: None },
    );
    let mut post = run.unparsed(2, Status::Diagnosed, "good.cpp:2:1: error");
    post.inputs = Some(vec![file("/s/good.cpp", 1, 0x98), file("/s/b.h", 21, 0x62)]);
    map.parsed_post(&post);
    let c = map.finish();
    assert!(!c.covers(true), "{c:?}");
    assert_eq!(c.unverified, [b"/s/b.h".to_vec()].into(), "{c:?}");
}

/// Mutant: the Tree arm drops the parsed reader's post inputs.
/// A parsed reader that reads the gap's new header only in the post image
/// covers it, as in the overlay form.
#[test]
fn zz_r2_tree_post_only_read_of_a_parsed_reader_covers_a_gap_input() {
    let run = Run::new(vec![], None);
    let main = b"/s/bad.cpp".to_vec();
    let allowed = [main.clone()].into();
    let to_subject = |p: &[u8]| match p.strip_prefix(b"/p/") {
        Some(rest) => [&b"/s/"[..], rest].concat(),
        None => p.to_vec(),
    };
    let mut gap = run.unparsed(1, Status::Diagnosed, "bad.cpp:1:1: unknown type");
    gap.inputs = Some(vec![file("/s/bad.cpp", 1, 0x99)]);
    let mut gap_post = gap.clone();
    gap_post.inputs = Some(vec![file("/p/bad.cpp", 1, 0x99), file("/p/b.h", 13, 0x42)]);
    let mut ok = run.verified(2);
    ok.inputs = Some(vec![file("/s/good.cpp", 1, 0x98)]);
    let mut ok_post = ok.clone();
    ok_post.inputs = Some(vec![file("/p/good.cpp", 1, 0x98), file("/p/b.h", 13, 0x42)]);
    let mut map = MapCoverage::default();
    map.observe(
        0,
        &main,
        &gap,
        &allowed,
        ImageReads::Tree { post: Some(&gap_post), to_subject: &to_subject },
    );
    map.observe(
        1,
        b"/s/good.cpp",
        &ok,
        &allowed,
        ImageReads::Tree { post: Some(&ok_post), to_subject: &to_subject },
    );
    let c = map.finish();
    assert!(c.covers(true), "{c:?}");
    assert!(c.unverified.is_empty(), "{c:?}");
}
