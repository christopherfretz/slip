//! Review probes, WP-545 third round. A reader whose map parsed but whose
//! post-image parse failed must not discharge a gap's changed input. The
//! transform's `parsed_post` refuses such a post (status must be Ok); the
//! standalone-verify form passes the same post through `observe`.
mod common;

use common::{Run, file, overlay};
use slip_model::Status;
use slip_verify::run::coverage::{ImageReads, MapCoverage};

/// Control: the transform path (`parsed_post`) keeps `/s/b.h` unverified when
/// the parsed reader's post parse failed.
#[test]
fn zz_r3_failed_post_via_parsed_post_keeps_gap_edit_unverified() {
    let run = Run::new(vec![], None);
    let image = overlay();
    let main = b"/s/bad.cpp".to_vec();
    let allowed = [main.clone()].into();
    let mut gap = run.unparsed(1, Status::Diagnosed, "bad.cpp:1:1: unknown type");
    gap.inputs = Some(vec![file("/s/bad.cpp", 1, 0x99), file("/s/b.h", 20, 0x52)]);
    let mut ok = run.verified(2);
    ok.inputs = Some(vec![file("/s/good.cpp", 1, 0x98)]);
    let mut post = run.unparsed(2, Status::Diagnosed, "good.cpp:2:1: error");
    post.inputs = Some(vec![file("/s/good.cpp", 1, 0x98), file("/s/b.h", 21, 0x62)]);
    let mut map = MapCoverage::default();
    map.observe(0, &main, &gap, &allowed, ImageReads::Overlay { overlay: &image, post: None });
    map.observe(1, b"/s/good.cpp", &ok, &allowed, ImageReads::Overlay { overlay: &image, post: None });
    map.parsed_post(&post);
    let c = map.finish();
    assert!(!c.rows[&0].allowed, "{c:?}");
    assert_eq!(c.unverified, [b"/s/b.h".to_vec()].into(), "{c:?}");
}

/// Same facts in the form standalone verify uses (overlay image, the reader's
/// failed post passed to `observe`). Expected to agree with the control.
#[test]
fn zz_r3_failed_post_via_observe_overlay_keeps_gap_edit_unverified() {
    let run = Run::new(vec![], None);
    let image = overlay();
    let main = b"/s/bad.cpp".to_vec();
    let allowed = [main.clone()].into();
    let mut gap = run.unparsed(1, Status::Diagnosed, "bad.cpp:1:1: unknown type");
    gap.inputs = Some(vec![file("/s/bad.cpp", 1, 0x99), file("/s/b.h", 20, 0x52)]);
    let mut ok = run.verified(2);
    ok.inputs = Some(vec![file("/s/good.cpp", 1, 0x98)]);
    let mut post = run.unparsed(2, Status::Diagnosed, "good.cpp:2:1: error");
    post.inputs = Some(vec![file("/s/good.cpp", 1, 0x98), file("/s/b.h", 21, 0x62)]);
    let mut map = MapCoverage::default();
    map.observe(0, &main, &gap, &allowed, ImageReads::Overlay { overlay: &image, post: None });
    map.observe(
        1,
        b"/s/good.cpp",
        &ok,
        &allowed,
        ImageReads::Overlay { overlay: &image, post: Some(&post) },
    );
    let c = map.finish();
    assert!(!c.rows[&0].allowed, "{c:?}");
    assert_eq!(c.unverified, [b"/s/b.h".to_vec()].into(), "{c:?}");
}

/// Same facts in the tree form (standalone verify with --root/--post).
#[test]
fn zz_r3_failed_post_via_observe_tree_keeps_gap_edit_unverified() {
    let run = Run::new(vec![], None);
    let main = b"/s/bad.cpp".to_vec();
    let allowed = [main.clone()].into();
    let to_subject = |p: &[u8]| match p.strip_prefix(b"/p/") {
        Some(rest) => [&b"/s/"[..], rest].concat(),
        None => p.to_vec(),
    };
    let mut gap = run.unparsed(1, Status::Diagnosed, "bad.cpp:1:1: unknown type");
    gap.inputs = Some(vec![file("/s/bad.cpp", 1, 0x99), file("/s/b.h", 20, 0x52)]);
    let mut gap_post = gap.clone();
    gap_post.inputs = Some(vec![file("/p/bad.cpp", 1, 0x99), file("/p/b.h", 21, 0x62)]);
    let mut ok = run.verified(2);
    ok.inputs = Some(vec![file("/s/good.cpp", 1, 0x98)]);
    let mut ok_post = run.unparsed(2, Status::Diagnosed, "good.cpp:2:1: error");
    ok_post.inputs = Some(vec![file("/p/good.cpp", 2, 0x97), file("/p/b.h", 21, 0x62)]);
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
    assert!(!c.rows[&0].allowed, "{c:?}");
    assert_eq!(c.unverified, [b"/s/b.h".to_vec()].into(), "{c:?}");
}
