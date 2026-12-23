//! THROWAWAY MEASUREMENT (WP-631), E1 ONLY: each friend definition of
//! [`crate::effects::injected`] as a counter named
//! `zz.e1.<hex of "entity key|entity|class key|class|place key|place|n">`.
//!
//! `place` is the last written, keyed member of a namespace made before the
//! friend's declaration, by Kiln's declaration numbers. It exists for this
//! count only and is no rule: the rule's anchor is Kiln's to record.

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::DeclKind;

use crate::keys::KeyRes;
use crate::walk::Walk;

pub(crate) fn counters(w: &mut Walk<'_>, out: &mut Vec<slip_model::Counter>) {
    let list = crate::effects::injected(w);
    if list.is_empty() {
        return;
    }
    let mut written = Vec::new();
    members(w, w.ast.tu, &mut written);
    written.sort_unstable();
    for (n, i) in list.into_iter().enumerate() {
        let before = written.partition_point(|&m| m < i.decl);
        let place = written[..before]
            .iter()
            .rev()
            .copied()
            .find(|&m| matches!(w.key(m), KeyRes::Key { .. }));
        let place = place.map_or_else(|| "start|start".to_owned(), |m| show(w, m));
        let row = format!("{}|{}|{place}|{n}", show(w, i.decl), show(w, i.class));
        // A counter's name is lower-case letters and digits: the row in hex.
        let hex: String = row.bytes().map(|b| format!("{b:02x}")).collect();
        let name = format!("zz.e1.{hex}");
        out.push(slip_model::Counter { name, value: 1 });
    }
}

fn show(w: &mut Walk<'_>, d: DeclId) -> String {
    let name = crate::names::display_name(w.ast, d).replace('|', "/");
    match w.key(d) {
        KeyRes::Key { id, .. } => format!("{id:?}|{name}"),
        KeyRes::None(_) => format!("-|{name}"),
    }
}

fn members(w: &Walk<'_>, ctx: DeclId, out: &mut Vec<DeclId>) {
    for m in w.ast.decls.members(ctx) {
        if matches!(
            w.ast.decls.get(m).kind(),
            DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export
        ) {
            members(w, m, out);
        } else if !crate::templ::instantiated_declaration(w, m) {
            out.push(m);
        }
    }
}
