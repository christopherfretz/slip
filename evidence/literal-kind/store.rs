//! Read-only diagnostic. Replay the recorded command against disk and a kept overlay.
use kiln_driver::{RequalSession, stringized_literal_kind};
use slip_digest::relax_str::kg5_alignment_counts;
use slip_kiln::kiln::{
    ast::{ExprId, NsCounterfactual, StringLitId, expr::ExprKind},
    pp::Origin,
};
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Phase, Plan, Status, hash::content_digest, overlay::Overlay};
use std::{
    collections::BTreeMap, env, ffi::OsStr, fs, os::unix::ffi::OsStrExt, path::Path, sync::Arc,
};

fn report(unit: &Unit<'_>) {
    let (ast, sm) = (unit.ast(), unit.sm());
    let pp = unit.pp_record().expect("preprocessing record");
    println!("errors={} alignment={:?}", unit.errors(), kg5_alignment_counts(unit));
    let session = RequalSession::new(ast, sm, pp, &NsCounterfactual::NONE);
    let exprs = || (1..=u32::try_from(ast.exprs.len()).unwrap()).map(ExprId::new);
    let mut casts = BTreeMap::new();
    for e in exprs() {
        if ast.exprs.get(e).kind() == ExprKind::ImplicitCastExpr
            && ast.exprs.get(ast.exprs.operand(e)).kind() == ExprKind::StringLiteral
        {
            casts
                .entry(ast.exprs.operand(e).index())
                .or_insert_with(Vec::new)
                .push(ast.exprs.cast_kind(e));
        }
    }
    for lit in exprs().filter(|&e| ast.exprs.get(e).kind() == ExprKind::StringLiteral) {
        let Some(id) = StringLitId::try_new(ast.exprs.get(lit).a()) else { continue };
        let bytes = String::from_utf8_lossy(ast.strings.get(id).1);
        for loc in ast.string_token_locs(lit) {
            let Some(at) = sm.line_col(sm.expansion_loc(loc)) else { continue };
            if Some(at.file) != unit.main_file() || loc.is_file() {
                continue;
            }
            let mut from = loc;
            let mut hops = 0;
            while let Origin::Arg { from: parent, .. } = pp.origin(sm, from) {
                if parent == from || hops >= 128 {
                    break;
                }
                from = parent;
                hops += 1;
            }
            let tokens = pp.stringized_tokens(sm, from).map(|t| t.len());
            let kind = stringized_literal_kind(&session, loc);
            let cast = casts.get(&lit.index()).map_or(&[][..], Vec::as_slice);
            println!(
                "{}:{} {lit:?} {loc:?} kind={kind:?} casts={cast:?} arg_hops={hops} stringized_tokens={tokens:?} {bytes:?}",
                at.line, at.col
            );
        }
    }
}
fn main() {
    let args: Vec<_> = env::args().collect();
    assert!(args.len() >= 5, "usage: literal-store STORE PLAN_ID OVERLAY_ID READER.cpp ...");
    let store = Path::new(&args[1]);
    let (plan, pid) = Plan::from_bytes_with_id(
        &fs::read(store.join(format!("plans/{}.plan", args[2]))).expect("plan"),
    )
    .expect("decode plan");
    let (overlay, oid) = Overlay::from_bytes_with_id(
        &fs::read(store.join(format!("overlays/{}.ovly", args[3]))).expect("overlay"),
    )
    .expect("decode overlay");
    assert_eq!(pid.to_string(), args[2]);
    assert_eq!(oid.to_string(), args[3]);
    let mut image = Vec::new();
    for file in &overlay.files {
        let path = Path::new(OsStr::from_bytes(&file.path));
        let before = fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(content_digest(&before), file.pre.content, "wrong pre-image {}", path.display());
        let bytes =
            fs::read(store.join("blobs").join(file.post.content.to_string())).expect("post blob");
        assert_eq!(content_digest(&bytes), file.post.content);
        image.push((file.path.as_slice(), Arc::<[u8]>::from(bytes)));
    }
    println!("plan={pid} overlay={oid} files={}", image.len());
    for name in &args[4..] {
        let mut count = 0;
        for observer in &plan.observers {
            let path = Path::new(OsStr::from_bytes(&observer.main.path));
            if !path.ends_with(name) {
                continue;
            }
            count += 1;
            for (side, files) in [("pre", &[][..]), ("post", image.as_slice())] {
                println!("reader={name} observer={} side={side}", observer.id);
                let mut opts = ParseOptions::default();
                opts.written = true;
                opts.pp_record = true;
                opts.lookups = true;
                opts.overlay = files;
                let (shard, out) = parse_observer_with(observer, Phase::Map, 0, opts, report)
                    .expect("parse reader");
                assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
                out.expect("missing parse result");
            }
        }
        assert_ne!(count, 0, "no observer for {name}");
    }
}
