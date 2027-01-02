//! WP-950. What a reader that does not parse declares twice, before the edits: a key
//! of the image alone does not say that the rule gave it.
use super::{Image, Loaded, Params, Phase, Pre, Side, first_difference};
use crate::migrate_run::before;
use slip_kiln::ParseOptions;
use slip_kiln::diagnostics::Declared;
use slip_model::keys::{KeyKind, Rule, RuleTable};
use slip_model::{Observer, Status};
use slip_refactor::declared_twice::{Move, Wanted, beside_namespace, collide, ruled};
use std::sync::Arc;

/// Parse the source of the reader once more, with its own command, and say of
/// each row what the rule makes of its declaration there. Only two rows of one
/// key ask for it, or a namespace beside another entity (WP-997). A row that has no
/// answer shows no collision.
pub(super) fn add(
    rows: &mut [Declared],
    pre: Option<&Pre>,
    observer: &Observer,
    params: &Params,
    image: &Loaded<'_>,
) {
    let beside = beside_namespace(rows);
    let Some(pre) = pre.filter(|_| beside || collide(rows)) else { return };
    // Verify has the rule from the image to the source.
    let forward = |rule: &Rule| Rule {
        parent: rule.to_parent,
        name: rule.to_name.clone(),
        to_parent: rule.parent,
        to_name: rule.name.clone(),
        ..rule.clone()
    };
    let rules = params.declared.rules().rules().iter().map(forward).collect();
    let Ok(rules) = RuleTable::new(rules) else { return };
    let of = Move { rules: &rules, files: params.declared.files(), stays: params.declared.kept() };
    let place = |(path, at): &(Vec<u8>, u64)| (path.clone(), before(image.overlay(), path, *at));
    let places = |row: &Declared| (place(&row.written), place(&row.expanded));
    let spaces = rows.iter().filter(|row| beside && row.kind == KeyKind::Namespace);
    let wanted = Wanted {
        places: rows.iter().map(places).collect(),
        namespaces: spaces.map(|row| row.key).collect(),
    };
    let buffers = pre.buffers.iter().map(|(path, text)| (path.as_slice(), Arc::clone(text)));
    let buffers: Vec<_> = buffers.collect();
    let mut options = ParseOptions::default();
    options.overlay = &buffers;
    // What a file is owned by depends on how it is included.
    (options.pp_record, options.resolve_skipped_includes) = (true, true);
    // The image that gave the rows is parsed with ladders (WP-1135).
    options.odr_uses = true;
    let parse = |unit: &slip_kiln::Unit<'_>, subject: &dyn Fn(&[u8]) -> Vec<u8>| {
        if unit.errors() == 0 { ruled(unit, subject, &wanted, &of) } else { Vec::new() }
    };
    let (map, source) = (Phase::Map, &params.image);
    let parsed =
        Image::parse_unit(source, observer, Side::Pre, map, params.pre, options, None, parse);
    let Ok((shard, Some(found))) = parsed else { return };
    // It has to be the source that the image was made from.
    let read = |shard: &slip_model::Shard| shard.inputs.clone().unwrap_or_default();
    if shard.outcome.status != Status::Ok
        || first_difference(&read(&shard), &read(&pre.shard)).is_some()
    {
        return;
    }
    for row in rows {
        let at = places(row);
        let here = found.iter().filter(|(place, kind, _)| *place == at && *kind == row.kind);
        let mut here: Vec<_> = here.map(|(.., ruled)| *ruled).collect();
        // One expansion can write two declarations with one token.
        here.sort_by_key(|ruled| (ruled.key != row.key, *ruled));
        // An edit can write an opening, which then is at no place of the source.
        let by_key = || {
            let mut of_key = found.iter().filter(|(_, kind, ruled)| {
                *kind == KeyKind::Namespace && row.kind == *kind && ruled.key == row.key
            });
            of_key.next().map(|(.., ruled)| *ruled)
        };
        row.source = here.first().copied().or_else(by_key);
    }
}
