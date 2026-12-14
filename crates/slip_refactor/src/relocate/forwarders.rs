//! Text placed between the certified closing and reopening pieces of a W1 half.

use std::collections::BTreeSet;

use slip_model::forwarders::{FileForwarders, Forwarder, ForwarderHalf, ForwarderPaths};
use slip_model::keys::Name;
use slip_model::migrate::MigrateRule;
use slip_model::{Digest, Piece};

pub(super) fn at_half(
    planned: &FileForwarders,
    opening: u64,
    at: u64,
    half: ForwarderHalf,
) -> impl Iterator<Item = &Forwarder> {
    planned.entries.iter().filter(move |f| {
        f.opening == opening
            && f.at == at
            && !f.half.at_end()
            && f.half.is_trailing() == half.is_trailing()
    })
}

pub(super) fn render<'a>(
    forwarders: impl Iterator<Item = &'a Forwarder>,
    rule: &MigrateRule,
) -> Result<(Vec<Piece>, BTreeSet<Digest>), String> {
    let mut pieces = Vec::new();
    let mut units = BTreeSet::new();
    for forwarder in forwarders {
        let scope: Vec<_> = forwarder.target.scope.iter().map(|c| c.name.as_slice()).collect();
        let names = ForwarderPaths::new(&scope, rule, forwarder.half)?;
        let scope = &names.scope[rule.from.len() - 1..];
        for name in scope {
            pieces.push(Piece::Literal(b" namespace ".to_vec()));
            pieces.push(identifier(name));
            pieces.push(Piece::Literal(b" {".to_vec()));
        }
        pieces.push(Piece::Literal(b" using ".to_vec()));
        for name in &names.qualifier {
            pieces.push(Piece::Literal(b"::".to_vec()));
            pieces.push(identifier(name));
        }
        pieces.push(Piece::Literal(b"::".to_vec()));
        // The designator's bytes were written by Kiln's simple-name printer
        // during extraction. This also preserves multi-token operator names.
        pieces.push(match &forwarder.target.name {
            Name::Identifier(name) => identifier(name),
            _ => Piece::Literal(forwarder.target.spelling.clone()),
        });
        let mut close = vec![b';'];
        close.extend(std::iter::repeat_n(b'}', scope.len()));
        pieces.push(Piece::Literal(close));
        for usage in &forwarder.uses {
            units.extend([usage.pair.holder, usage.pair.candidate]);
        }
    }
    Ok((pieces, units))
}

fn identifier(text: &[u8]) -> Piece {
    Piece::Identifier { text: text.to_vec(), key: None }
}
