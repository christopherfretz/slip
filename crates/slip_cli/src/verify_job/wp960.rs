//! Stand-in only. Read a judged overlay and compare owned row streams.
use super::*;
use slip_kiln::kiln::{ast::ExprId, outcome::StreamNode};
use std::collections::HashMap as Casts;
type Snapshot = Casts<ExprId, (String, Vec<u32>)>;

fn cast_paths(unit: &Unit<'_>) -> Snapshot {
    // Save values under ids of this parse only. A StreamNode from a side
    // is meaningful only with that side's snapshot.
    let ast = unit.ast();
    let exprs = &ast.exprs;
    (1..=u32::try_from(exprs.len()).unwrap())
        .filter_map(|i| {
            let id = ExprId::new(i);
            if !exprs.get(id).kind().is_cast() {
                return None;
            }
            let path = exprs.cast_path(id).map(|x| ast.lists.get(x).to_vec()).unwrap_or_default();
            Some((id, (format!("{:?}", exprs.cast_kind(id)), path)))
        })
        .collect()
}

use slip_digest::{ReadOnly, ReadOnlyFiles, map::with_input};
use slip_exec::worker::PostImage;
use slip_kiln::{
    Unit,
    kiln::outcome::{OutcomeMap, RowStream, first_difference},
};
use slip_refactor::relocate::requalify::{ReaderOutcome, with_judged_move};

#[test]
#[ignore]
fn wp960_explain() {
    let env = |k| std::env::var(k).unwrap();
    let id = |k| Digest::from_hex(&env(k)).unwrap();
    let store = Store::open_existing(Path::new(&env("WP960_STORE"))).unwrap();
    let plan =
        slip_model::Plan::from_bytes(&store.read_plan(&id("PLAN")).unwrap().unwrap()).unwrap();
    let observer = plan.observers.iter().find(|o| o.id == id("OBSERVER")).unwrap();
    let declared =
        Declared::from_bytes(&store.read_declared(&id("DECLARED")).unwrap().unwrap()).unwrap();
    let image = Image::from_post(&store, &PostImage::Overlay(id("OVERLAY"))).unwrap();
    let (oid, overlay) = image.overlay_of().unwrap();
    let mut loaded = Loaded::new(overlay, oid);
    loaded.index().unwrap();
    loaded.load_all(&store).unwrap();
    let edits = overlay_markable_edits(Some(overlay));
    let rule = MigrateRule::parse("clang", "llvm").unwrap();
    let keys: Vec<_> =
        env("KEYS").split_whitespace().map(|s| u128::from_str_radix(s, 16).unwrap()).collect();
    let pre = 9223372036854775808;
    let shard = Shard::from_bytes(
        &store.read_shard(&id("PLAN"), Phase::Map, pre, &observer.id).unwrap().unwrap(),
    )
    .unwrap();
    assert!(shard.base_image.is_none());
    let parse = |side: Side| {
        let mut opts = match side {
            Side::Pre => pre_image_parse_options(&declared, &edits),
            Side::Post => overlay_walk_parse_options(&declared, &loaded, &edits),
        };
        directive_recording(&mut opts, true, side).unwrap();
        opts.decl_extents_only = true;
        let (phase, round) =
            if side == Side::Pre { (Phase::Map, pre) } else { (Phase::Verify, pre + 1) };
        let (shard, streams) = image
            .parse_unit(observer, side, phase, round, opts, None, |unit: &Unit<'_>, subject| {
                assert_eq!(unit.errors(), 0);
                let stream = unit.wp960_stream.unwrap();
                let collect = |map: OutcomeMap<'_>| -> Vec<RowStream> {
                    keys.iter()
                        .map(|&k| {
                            stream(map, k).unwrap_or_else(|e| panic!("{side:?} {k:032x}: {e}"))
                        })
                        .collect()
                };
                match side {
                    Side::Pre => with_input(unit, subject, |input| {
                        let files =
                            ReadOnlyFiles::new(declared.files(), input.sm, input.subject_path);
                        with_judged_move(
                            input,
                            &rule,
                            declared.kept(),
                            ReadOnly::files(&files),
                            |map| {
                                let rows = collect(OutcomeMap::Move(map));
                                (rows, ReaderOutcome::moved(unit, map).unwrap(), cast_paths(unit))
                            },
                        )
                        .unwrap()
                    })
                    .unwrap(),
                    Side::Post => (
                        collect(OutcomeMap::Identity),
                        ReaderOutcome::plain(unit).unwrap(),
                        cast_paths(unit),
                    ),
                }
            })
            .unwrap();
        assert_eq!(shard.outcome.status, Status::Ok);
        eprintln!("extracted {side:?} {} streams", keys.len());
        streams.unwrap()
    };
    let (src, a, src_casts) = parse(Side::Pre);
    let (img, b, img_casts) = parse(Side::Post);
    let result = a.compare(&b);
    eprintln!("verdict {:?} live {:?}", result.unit, result.live);
    for r in result.rows.iter().take(3) {
        eprintln!("FIRST {:?} {:?} {}", r.key, r.verdict, r.name);
    }
    // This pin exposes no length accessor. Read only the leading byte list
    // of derived Debug and check its shape before counting its elements.
    let bytes_of = |stream: &RowStream| {
        let debug = format!("{stream:?}");
        let bytes = debug
            .strip_prefix("RowStream { bytes: [")
            .unwrap()
            .split_once("], nodes: [")
            .unwrap()
            .0;
        if bytes.is_empty() {
            Vec::new()
        } else {
            bytes.split(", ").map(|b| b.parse::<u8>().unwrap()).collect::<Vec<_>>()
        }
    };
    let show =
        |which: &str, left: &[RowStream], right: &[RowStream], pre: &Snapshot, post: &Snapshot| {
            for ((k, b), a) in keys.iter().zip(left).zip(right) {
                let (bb, aa) = (bytes_of(b), bytes_of(a));
                eprintln!("LENGTH\t{which}\t{k:032x}\t{}\t{}", bb.len(), aa.len());
                if let Some(diff) = first_difference(b, a) {
                    eprintln!("DIFF\t{which}\t{k:032x}\t{}", diff.offset);
                    for (side, nodes, casts, bytes) in
                        [("before", diff.before, pre, &bb), ("after", diff.after, post, &aa)]
                    {
                        if let Some(StreamNode::Expr(id)) = nodes.first().map(|n| n.node) {
                            if let Some((kind, path)) = casts.get(&id) {
                                let a = diff.offset.saturating_sub(5);
                                let z = (diff.offset + 6).min(bytes.len());
                                eprintln!(
                                    "CAST\t{which}\t{k:032x}\t{side}\t{kind}\t{path:?}\t{a}\t{:?}",
                                    &bytes[a..z]
                                );
                            }
                        }
                        for (i, node) in nodes.iter().enumerate() {
                            let (file, off) = node.place.as_ref().map_or_else(
                                || ("-".to_owned(), 0),
                                |p| (p.file.to_string(), p.offset),
                            );
                            eprintln!(
                                "NODE\t{which}\t{k:032x}\t{side}\t{i}\t{:?}\t{file}\t{off}",
                                node.kind
                            );
                        }
                    }
                } else {
                    eprintln!("SAME\t{which}\t{k:032x}");
                }
            }
        };
    show("move", &src, &img, &src_casts, &img_casts);
    if std::env::var_os("CONTROLS").is_some() {
        let (src2, _, cast2) = parse(Side::Pre);
        show("source-repeat", &src, &src2, &src_casts, &cast2);
        let (img2, _, cast3) = parse(Side::Post);
        show("image-repeat", &img, &img2, &img_casts, &cast3);
    }
}
