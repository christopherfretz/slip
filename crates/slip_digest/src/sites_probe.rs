//! THROWAWAY (WP-799 count): prints where the rows named by the key list
//! `SLIP_SITE_KEYS` happened, to `SLIP_SITE_OUT`, one tab-separated line per
//! site: side, main file, row key, row name, chain, place, holder's key,
//! holder's kind, holder's name, symbol, use, where. Never lands.

use std::collections::{BTreeSet, HashSet, VecDeque};
use std::io::Write as _;

use slip_kiln::kiln::abi::emission::{Emit, EmissionOpts};
use slip_kiln::kiln::abi::mangle;
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::written_refs::{SelectionPlace, SubstKeyId, SubstKind};
use slip_kiln::kiln::source::Loc;

use crate::units::Written;
use crate::walk::Walk;

/// `SLIP_BINDINGS_OUT`: one line for each structured binding outside of
/// functions, of every walk (map or verify): side, main file, name, where.
fn bindings(w: &Walk<'_>) {
    let Some(out) = std::env::var_os("SLIP_BINDINGS_OUT") else { return };
    let ast = w.ast;
    let main = w
        .inclusions
        .and_then(|i| i.main_file)
        .map_or_else(String::new, |f| w.sm.file_name(f).to_owned());
    let side = if w.rules.is_empty() { "pre" } else { "post" };
    let mut text = String::new();
    let mut count = 0;
    for d in ast.decls.ids().filter(|&d| ast.decls.is_decomposition(d)) {
        if mangle::enclosing_function(ast, d).is_some() {
            continue;
        }
        count += 1;
        let at = match w.sm.line_col(w.sm.expansion_loc(ast.decls.get(d).loc())) {
            Some(lc) => format!("{}:{}", w.sm.file_name(lc.file), lc.line),
            None => "?".to_owned(),
        };
        let names: Vec<_> = (ast.decls.decomp_bindings(d).into_iter())
            .flat_map(|l| ast.lists.iter::<DeclId>(l))
            .map(|b| crate::names::display_name(ast, b))
            .collect();
        let name = names.join(", ");
        text.push_str(&format!("binding\t{side}\t{main}\t{name}\t{at}\n"));
    }
    text.push_str(&format!("walked\t{side}\t{main}\t{count}\t{}\n", ast.decls.len()));
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(out) {
        let _ = file.write_all(text.as_bytes());
    }
}

pub(crate) fn print(w: &Walk<'_>, written: &[Written]) {
    bindings(w);
    let (Some(keys), Some(out)) =
        (std::env::var_os("SLIP_SITE_KEYS"), std::env::var_os("SLIP_SITE_OUT"))
    else {
        return;
    };
    let keys: HashSet<String> =
        std::fs::read_to_string(keys).unwrap_or_default().lines().map(str::to_owned).collect();
    let also = std::env::var("SLIP_SITE_NAMES").ok();
    let ast = w.ast;
    let refs = &ast.written_refs;
    let side = if w.rules.is_empty() { "pre" } else { "post" };
    let main = w
        .inclusions
        .and_then(|i| i.main_file)
        .map_or_else(String::new, |f| w.sm.file_name(f).to_owned());
    let level = std::env::var("SLIP_SITE_COMPAT").ok().and_then(|v| v.parse().ok()).unwrap_or(22);
    let mut anon = mangle::AnonIds::new().with_clang_compat(level);
    let emit = Emit::new(ast, EmissionOpts { clang_compat: level, ..EmissionOpts::default() });
    let at = |loc: Loc| match w.sm.line_col(w.sm.expansion_loc(loc)) {
        Some(lc) => format!("{}:{}", w.sm.file_name(lc.file), lc.line),
        None => "?".to_owned(),
    };
    // What a holder is: its unit's key, its kind, its name, the symbol of its
    // function and whether the unit uses it.
    let mut holder = |d: Option<DeclId>| -> String {
        let Some(d) = d else { return "-\tnone\t-\t-\t-".to_owned() };
        let key = written
            .iter()
            .find(|u| u.entity == Some(ast.first(d)) && u.part.is_none())
            .map_or_else(|| "-".to_owned(), |u| u.key.to_string());
        let kind = ast.decls.get(d).kind();
        let function = if kind.is_function() { Some(d) } else { mangle::enclosing_function(ast, d) };
        let entity = function.unwrap_or(d);
        let templated = emit.is_templated(entity);
        let state = ast.odr_use(entity).map_or_else(
            || "no-entity".to_owned(),
            |u| {
                let kinds: Vec<_> = u.kinds.iter().map(|k| format!("{k:?}")).collect();
                let emission = if ast.decls.get(entity).kind().is_function() {
                    format!("{:?}", emit.function(ast.first(entity)))
                } else {
                    "variable".to_owned()
                };
                format!("{:?} [{}] {emission}", u.state, kinds.join(" "))
            },
        );
        let symbol = if templated {
            "templated".to_owned()
        } else if ast.odr_use(entity).is_some() {
            mangle::mangle_decl(ast, &mut anon, ast.first(entity))
        } else {
            "-".to_owned()
        };
        let name = crate::names::display_name(ast, entity);
        let within = if function.is_some_and(|f| f != d) { " in function" } else { "" };
        format!("{key}\t{kind:?}{within}\t{name}\t{symbol}\t{state}")
    };
    let names: std::collections::HashMap<_, _> =
        crate::names::names(w, written).into_iter().collect();
    let mut lines = BTreeSet::new();
    for u in written {
        let key = u.key.to_string();
        let name = names.get(&u.key).map_or("?", String::as_str);
        // SLIP_SITE_NAMES: every row whose name has this text too, to try the
        // tool on rows that do not differ.
        if !keys.contains(&key) && !also.as_ref().is_some_and(|a| name.contains(a.as_str())) {
            continue;
        }
        let head = format!("{side}\t{main}\t{key}\t{name}");
        let Some(id) = u.part.as_deref().and_then(|p| p.substitution.as_ref()).map(|s| s.key)
        else {
            lines.insert(format!("{head}\t0\tentity\t{}\t-", holder(u.entity)));
            continue;
        };
        let Some(id) = id else {
            lines.insert(format!("{head}\t0\tsentinel\t{}\t-", holder(None)));
            continue;
        };
        let outcome = format!("{:?}", refs.subst_key(id).outcome);
        let mut seen: HashSet<SubstKeyId> = HashSet::from([id]);
        let mut todo = VecDeque::from([(id, 0u32)]);
        while let Some((id, depth)) = todo.pop_front() {
            // Once the specialization is instantiated, a later use of the match
            // can have no place, whatever the mark. A key with a place that is
            // such a match is no better known.
            if refs.subst_key(id).kind == SubstKind::PartialMatch {
                lines.insert(format!("{head}\t{depth}\tpartial\t{}\t-", holder(None)));
            }
            if let Some(why) = refs.subst_place_incomplete(id) {
                let row = format!("{head}\t{depth}\tincomplete:{why:?}:{outcome}");
                lines.insert(format!("{row}\t{}\t-", holder(None)));
            }
            let places = refs.subst_attempt_places(id);
            if places.is_empty() {
                let row = format!("{head}\t{depth}\tnoplace:{outcome}");
                lines.insert(format!("{row}\t{}\t-", holder(None)));
            }
            for &p in places {
                let (what, d, loc) = match p {
                    SelectionPlace::Subst(o) => {
                        if seen.insert(o) {
                            todo.push_back((o, depth + 1));
                        }
                        continue;
                    }
                    SelectionPlace::Written(r) => {
                        let r = refs.get(r);
                        (format!("written:{:?}", r.role), r.enclosing, r.range.lo)
                    }
                    SelectionPlace::Spec(s) => {
                        let s = refs.spec(s);
                        let r = refs.get(s.entry);
                        (format!("spec:{:?}", r.role), Some(s.spec), r.range.lo)
                    }
                    SelectionPlace::TokenLess(t) => {
                        let t = refs.token_less(t);
                        (format!("tokenless:{:?}", t.role), t.spec.or(t.holder), t.loc)
                    }
                    SelectionPlace::SpecEntry { spec, entry } => {
                        let r = refs.get(entry);
                        (format!("specentry:{:?}", r.role), Some(spec), r.range.lo)
                    }
                };
                let row = format!("{head}\t{depth}\t{what}:{outcome}");
                lines.insert(format!("{row}\t{}\t{}", holder(d), at(loc)));
            }
        }
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).open(out);
    if let Ok(mut file) = file {
        let mut text = format!("{side}\t{main}\twalked\t{} units\n", written.len());
        for line in lines {
            text.push_str(&line);
            text.push('\n');
        }
        let _ = file.write_all(text.as_bytes());
    }
}
