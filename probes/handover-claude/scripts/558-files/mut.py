# Applies all mutants behind slip_model::zz(n). Undone with restore (git checkout of the source parts).
import sys
def sub(p, pairs):
    s=open(p).read()
    for a,b in pairs:
        assert s.count(a)==1,(p,s.count(a),a)
        s=s.replace(a,b)
    open(p,'w').write(s)
Z='slip_model::zz'
sub('slip_model/src/lib.rs',[("pub use token_use::TokenUse;\n","""pub use token_use::TokenUse;
pub fn zz(n: u32) -> bool {
    static V: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("ZZ_MUT").ok().and_then(|v| v.parse().ok()).unwrap_or(0)) == n
}
""")])
# blame.rs observe
sub('slip_cli/src/migrate_run/blame.rs',[
("""                    self.directives.entry(at.clone()).or_default().insert(d.nominated);
                    let uses = self.directive_uses.entry(at).or_default();
                    uses.keys.extend(d.reached);
                    uses.unkeyed |= d.reached_unkeyed;
                    match d.witnesses {
                        DirectiveWitnessRecord::Unknown { .. } => uses.unknown = true,
                        DirectiveWitnessRecord::Exact { keys, namespaces, unkeyed } => {
                            uses.keys.extend(keys);
                            uses.unkeyed |= unkeyed;
                            uses.namespaces.extend(namespaces);
                        }
                    }
""","""                    use slip_model::zz;
                    self.directives.entry(at.clone()).or_default().insert(d.nominated);
                    let at = if zz(218) { (at.0, 0) } else { at };
                    let fresh = !self.directive_uses.contains_key(&at);
                    let uses = self.directive_uses.entry(at).or_default();
                    if zz(219) && !fresh { continue; }
                    if zz(220) { *uses = DirectiveUses::default(); }
                    let none = uses.keys.is_empty() && uses.namespaces.is_empty() && !uses.unknown && !uses.unkeyed;
                    let reached: Vec<_> = if zz(212) { d.reached.into_iter().take(1).collect() }
                        else if zz(213) { d.reached.into_iter().last().into_iter().collect() } else { d.reached };
                    if zz(103) {}
                    else if zz(135) { if uses.keys.is_empty() { uses.keys.extend(reached); } }
                    else if zz(206) { uses.keys = reached.into_iter().collect(); }
                    else { uses.keys.extend(reached); }
                    if zz(209) {}
                    else if zz(131) { uses.unkeyed = d.reached_unkeyed; }
                    else if zz(132) { if none { uses.unkeyed |= d.reached_unkeyed; } }
                    else { uses.unkeyed |= d.reached_unkeyed; }
                    match d.witnesses {
                        DirectiveWitnessRecord::Unknown { .. } => {
                            if zz(200) {}
                            else if zz(203) { if none { uses.unknown = true; } }
                            else if zz(204) { if fresh { uses.unknown = true; } }
                            else { uses.unknown = true; }
                        }
                        DirectiveWitnessRecord::Exact { keys, namespaces, unkeyed } => {
                            if zz(202) { uses.unknown = false; }
                            let keys: Vec<_> = if zz(214) { keys.into_iter().take(1).collect() }
                                else if zz(215) { keys.into_iter().last().into_iter().collect() } else { keys };
                            if zz(201) {}
                            else if zz(205) { uses.keys = keys.into_iter().collect(); }
                            else if zz(207) { if uses.keys.is_empty() { uses.keys.extend(keys); } }
                            else { uses.keys.extend(keys); }
                            if zz(210) {}
                            else if zz(133) { uses.unkeyed = unkeyed || d.reached_unkeyed; }
                            else if zz(134) { uses.unkeyed |= unkeyed && uses.keys.is_empty(); }
                            else if zz(211) { uses.unkeyed = unkeyed; }
                            else if zz(208) { if fresh { uses.unkeyed |= unkeyed; } }
                            else { uses.unkeyed |= unkeyed; }
                            let namespaces: Vec<_> = if zz(216) { namespaces.into_iter().take(1).collect() }
                                else if zz(217) { namespaces.into_iter().last().into_iter().collect() } else { namespaces };
                            if zz(221) {}
                            else if zz(222) { uses.namespaces = namespaces.into_iter().collect(); }
                            else if zz(223) { if uses.namespaces.is_empty() { uses.namespaces.extend(namespaces); } }
                            else { uses.namespaces.extend(namespaces); }
                        }
                    }
"""),
])
# physical.rs
sub('slip_reduce/src/fold/physical.rs',[
("        self.namespace_units.clear();\n        let local","        use slip_model::zz;\n        if !zz(231) { self.namespace_units.clear(); }\n        let local"),
("(slip_model::migrate::local_unit_key(key, file), info));","(if zz(232) { *key } else { slip_model::migrate::local_unit_key(key, file) }, info))\n            .filter(|_| !zz(233));"),
("""            if info.ever_dependency || ctx.stay_set.contains_key(&key) {
                units.insert(None);
            } else if info.ever_unit {
                units.insert(Some(key));
            } else if info.units.is_empty() {
                units.insert(None);
            } else {
                units.extend(info.units.iter().copied().map(Some));
            }
""","""            if zz(141) { units.clear(); }
            if zz(234) && !units.is_empty() { continue; }
            let dependency = if zz(235) { false }
                else if zz(236) { info.ever_dependency && info.ever_unit }
                else if zz(237) { info.ever_dependency && info.ever_owned }
                else if zz(238) { info.ever_dependency && !info.ever_unit }
                else if zz(230) { info.ever_dependency && !info.ever_owned }
                else { info.ever_dependency };
            let stay = ctx.stay_set.contains_key(&key);
            let stay = if zz(239) { false } else if zz(143) { info.ever_unit && stay }
                else if zz(240) { !info.ever_unit && stay } else { stay };
            if if zz(241) { dependency && stay } else { dependency || stay } {
                if !zz(242) { units.insert(None); }
            } else if if zz(144) { info.ever_unit && info.units.is_empty() }
                else if zz(243) { false } else if zz(244) { true } else if zz(245) { !info.ever_unit }
                else { info.ever_unit } {
                units.insert(Some(key));
                if zz(246) { units.extend(info.units.iter().copied().map(Some)); }
            } else if info.units.is_empty() {
                if !zz(247) { units.insert(None); }
            } else if zz(142) {
                units.extend(info.units.iter().copied().last().map(Some));
            } else if zz(248) {
                units.extend(info.units.iter().copied().take(1).map(Some));
            } else if zz(249) {
                units.insert(None);
            } else {
                units.extend(info.units.iter().copied().map(Some));
            }
"""),
("""            .take_while(|(p, _)| p.starts_with(path))
            .flat_map(|(_, units)| units)
            .peekable();
        below.peek().is_some() && below.all(|unit| unit.as_ref().is_some_and(moves))
""","""            .take_while(|(p, _)| slip_model::zz(251) || p.starts_with(path))
            .filter(|(p, _)| !(slip_model::zz(252) && p.len() == path.len()))
            .filter(|(p, _)| !(slip_model::zz(253) && p.len() != path.len()))
            .flat_map(|(_, units)| units)
            .peekable();
        use slip_model::zz;
        if zz(254) { return below.all(|unit| unit.as_ref().is_some_and(moves)); }
        if zz(255) { return below.any(|unit| unit.as_ref().is_some_and(moves)); }
        if zz(256) { return below.next().is_some_and(|unit| unit.as_ref().is_some_and(moves)); }
        if zz(257) { return below.last().is_some_and(|unit| unit.as_ref().is_some_and(moves)); }
        if zz(258) { return below.peek().is_some() && below.all(|unit| unit.as_ref().is_none_or(moves)); }
        if zz(259) { return below.peek().is_some(); }
        below.peek().is_some() && below.all(|unit| unit.as_ref().is_some_and(moves))
"""),
])
# new_only.rs
sub('slip_cli/src/migrate_run/sweep/control/new_only.rs',[
("        let Some(unit) = evidence.get(id).filter(|u| !u.cut_short) else { continue };","            use slip_model::zz;\n            let Some(unit) = evidence.get(id).filter(|u| zz(401) || !u.cut_short) else { if zz(402) { break } else { continue } };"),
("    for id in verdict.rejected.keys() {","    let all: BTreeSet<Digest> = if slip_model::zz(403) { evidence.keys().copied().collect() } else { verdict.rejected.keys().copied().collect() };\n    for id in &all {\n        if slip_model::zz(404) && !sites.is_empty() { break; }\n        if slip_model::zz(405) { sites.clear(); }"),
("            for &i in &unit.namespace_misses {\n" if False else "        for &i in &unit.namespace_misses {\n","        let every: BTreeSet<usize> = (0..unit.diagnostics.len()).collect();\n        for (nth, &i) in (if zz(406) { &every } else { &unit.namespace_misses }).iter().enumerate() {\n            if zz(407) && nth != 0 { break; }\n            if zz(408) && nth + 1 != unit.namespace_misses.len() { continue; }\n"),
("            for point in diagnostic.sites.iter().filter(|s| s.kind == Kind::Caret) {\n","            for (nth, point) in diagnostic.sites.iter().enumerate().filter(|(_, s)| zz(409) || s.kind == Kind::Caret) {\n                if zz(410) && nth != 0 { break; }\n                if zz(411) && nth + 1 != diagnostic.sites.len() { continue; }\n"),
("                if point.file.content != file.post.content || point.file.size != file.post.size {","                if (!zz(412) && point.file.content != file.post.content) || (!zz(413) && point.file.size != file.post.size) {"),
("                    && pos.checked_sub(span.post_lo) == Some(2)\n","                    && (zz(414) || pos.checked_sub(span.post_lo) == Some(2))\n"),
("        let Site::Range(r) = at else { return None };\n        let p = &self.p;","        use slip_model::zz;\n        let Site::Range(r) = at else { return None };\n        let p = &self.p;"),
("        if !p.ladders.nominations.contains_key(r) || rule.from.len() != 1 || l.number() != 1 {","        if (!zz(261) && !p.ladders.nominations.contains_key(r)) || (!zz(262) && rule.from.len() != 1) || (!zz(263) && l.number() != 1) {"),
("            self.context.table.directives.get(&r.path)?.range(..=(r.lo, u64::MAX)).next_back()?;","            if zz(264) { self.context.table.directives.get(&r.path)?.range(..).next_back()? }\n            else if zz(265) { self.context.table.directives.get(&r.path)?.range(..=(r.lo, u64::MAX)).next()? }\n            else { self.context.table.directives.get(&r.path)?.range(..=(r.lo, u64::MAX)).next_back()? };"),
("""        if owners.len() != 1
            || (lo, hi) != (r.lo, r.hi)
            || names.len() != 1
            || !names.contains(&rule.from)
        {""","""        if (!zz(266) && owners.len() != 1)
            || (!zz(267) && lo != r.lo)
            || (!zz(268) && hi != r.hi)
            || (!zz(269) && names.len() != 1)
            || (!zz(270) && !names.contains(&rule.from))
        {"""),
("        if l.chosen() != &pair || l.rungs().len() != 2 || l.subjects != BTreeSet::from([key]) {","""        if (!zz(271) && l.chosen() != &pair) || (!zz(272) && l.rungs().len() != 2)
            || (!zz(273) && !zz(274) && !zz(275) && l.subjects != BTreeSet::from([key]))
            || (zz(274) && !l.subjects.contains(&key))
            || (zz(275) && !l.subjects.is_subset(&BTreeSet::from([key]))) {"""),
("        let uses = p.survey.directive_uses.get(&origin)?;","        let empty = blame::DirectiveUses::default();\n        let uses = if zz(276) { p.survey.directive_uses.get(&origin).unwrap_or(&empty) } else { p.survey.directive_uses.get(&origin)? };"),
("""            self.movers.contains(key)
                && !p.pins.contains(key)
                && !p.withdrawal.entities.contains(key)
                && !p.shared_writes.contains(key)""","""            (zz(277) || self.movers.contains(key))
                && (zz(278) || !p.pins.contains(key))
                && (zz(279) || !p.withdrawal.entities.contains(key))
                && (zz(280) || !p.shared_writes.contains(key))"""),
("""        if uses.unknown
            || uses.unkeyed
            || !uses.keys.iter().all(moves)
            || uses.namespaces.iter().any(|ns| !self.context.table.namespace_moves(ns, &moves))
        {""","""        let stays = |ns: &Vec<Vec<u8>>| !self.context.table.namespace_moves(ns, &moves);
        let keys = if zz(102) { false }
            else if zz(281) { !uses.keys.is_empty() && !uses.keys.iter().any(moves) }
            else if zz(282) { uses.keys.first().is_some_and(|k| !moves(k)) }
            else if zz(283) { uses.keys.last().is_some_and(|k| !moves(k)) }
            else { !uses.keys.iter().all(moves) };
        let spaces = if zz(284) { false }
            else if zz(285) { !uses.namespaces.is_empty() && uses.namespaces.iter().all(stays) }
            else if zz(286) { uses.namespaces.first().is_some_and(stays) }
            else if zz(287) { uses.namespaces.last().is_some_and(stays) }
            else { uses.namespaces.iter().any(stays) };
        if !zz(101) && ((!zz(288) && uses.unknown)
            || (!zz(289) && uses.unkeyed)
            || keys
            || spaces)
        {"""),
(".filter(|o| o.number() != 0)",".filter(|o| if zz(155) { true } else if zz(290) { false } else { o.number() != 0 })"),
("            if other.unit.is_some() || !duplicate(other.chosen(), end, &new) {","            if (!zz(291) && other.unit.is_some()) || (!zz(292) && !duplicate(other.chosen(), end, &new)) {"),
("            retire = Some(slot);","            if !zz(293) { retire = Some(slot); }"),
("            subjects: vec![key],\n            unit: vec![],\n        });\n        let mut trial","            subjects: if zz(294) { vec![] } else { vec![key] },\n            unit: vec![],\n        });\n        let mut trial"),
("    let Rung::Write { pieces, token: Some(token) } = rung else { return false };\n    if token.hi != end || token.lo.checked_add(1) != Some(end) {\n        return false;","    use slip_model::zz;\n    let some = slip_model::edits::TokenRange { lo: end - 1, hi: end };\n    let Rung::Write { pieces, token } = rung else { return false };\n    let token = match token { Some(t) => t, None if zz(301) => &some, None => return false };\n    if (!zz(302) && token.hi != end) || (!zz(303) && token.lo.checked_add(1) != Some(end)) {\n        return false;"),
("            _ => return false,\n        }\n    }\n    bytes ==","            _ if zz(304) => {}\n            _ => return false,\n        }\n    }\n    if zz(305) { return bytes.starts_with(format!(\"using namespace ::{name};\").as_bytes()); }\n    if zz(306) { return bytes.ends_with(format!(\"using namespace ::{name};\").as_bytes()); }\n    bytes =="),
("        let m = &control.judgment.evidence;\n        for (delta, site) in &self.tried {","        use slip_model::zz;\n        let m = &control.judgment.evidence;\n        for (delta, site) in &self.tried {"),
("            if !matches!(delta, Delta::Step { write, .. } if *write == l.chosen().content_id().0) {","            if !zz(311) && !matches!(delta, Delta::Step { write, .. } if *write == l.chosen().content_id().0) {"),
("""            if m.requests.get(site).is_some_and(|readers| {
                readers.keys().any(|id| m.verdict.rejected.contains_key(&Digest(*id)))
            }) {
                self.blocked.insert(site.clone(), "no_common_directive_form");
            } else {
                self.blocked.remove(site);
            }""","""            let hit = |id: &protocol::Digest| m.verdict.rejected.contains_key(&Digest(*id));
            if if zz(312) { !m.verdict.rejected.is_empty() } else { m.requests.get(site).is_some_and(|readers| {
                if zz(313) { true } else if zz(314) { readers.keys().all(hit) }
                else if zz(315) { readers.keys().next().is_some_and(hit) }
                else if zz(316) { readers.keys().last().is_some_and(hit) }
                else { readers.keys().any(hit) }
            }) } {
                if !zz(317) { self.blocked.insert(site.clone(), "no_common_directive_form"); }
            } else if !zz(318) {
                self.blocked.remove(site);
            }"""),
("        let mut skips = self.blocked;","        use slip_model::zz;\n        let mut skips = if zz(319) { BTreeMap::new() } else { self.blocked };"),
("            let result = ledger.history.iter().rev().find(|(unit, decision)| {\n                unit.contains(&d)\n                    && matches!(\n                        decision,\n                        protocol::Decision::Accepted | protocol::Decision::Refuted { .. }\n                    )\n            });","""            let hit = |(unit, decision): &&(protocol::UnitId, protocol::Decision)| {
                (zz(321) || unit.contains(&d))
                    && (zz(322) || matches!(
                        decision,
                        protocol::Decision::Accepted | protocol::Decision::Refuted { .. }
                    ))
                    && !(zz(323) && matches!(decision, protocol::Decision::Accepted))
                    && !(zz(329) && unit.len() != 1)
            };
            let result = if zz(324) { ledger.history.iter().find(hit) } else { ledger.history.iter().rev().find(hit) };"""),
("                skips.insert(site, \"no_common_directive_form\");","                if zz(325) { skips.entry(site).or_insert(\"no_common_directive_form\"); }\n                else if !zz(326) { skips.insert(site, \"no_common_directive_form\"); }"),
("        if !skips.is_empty()\n","        if (zz(327) || !skips.is_empty())\n"),
])
sub('slip_cli/src/migrate_run/sweep/control/proposals.rs',[
# owned copy, so the no-continue mutant (380) borrows nothing across remember_step
("            let Some(l) = self.p.ladders.sites.get(at) else { continue };\n            if l.unit","            let Some(l) = self.p.ladders.sites.get(at).cloned() else { continue };\n            if l.unit"),
("                if l != &write.before {","                if !slip_model::zz(381) && l != &write.before {"),
("                    p.ladders.sites.insert(write.at.clone(), write.before.clone());","                    if !slip_model::zz(382) { p.ladders.sites.insert(write.at.clone(), write.before.clone()); }"),
("        self.directive_forms.observe(c);\n","        use slip_model::zz;\n        if !zz(371) { self.directive_forms.observe(c); }\n"),
("            if l.unit.is_some() || self.p.ladders.dropped.contains_key(at) {","            if (!zz(372) && l.unit.is_some()) || (!zz(373) && self.p.ladders.dropped.contains_key(at)) {"),
("            if m.missing_roots.contains(at)\n","            if (zz(151) || m.missing_roots.contains(at))\n"),
("                        self.directive_forms.blocked.insert(at.clone(), reason);","                        if zz(374) {} else if zz(375) { self.directive_forms.blocked.entry(at.clone()).or_insert(reason); }\n                        else { self.directive_forms.blocked.insert(at.clone(), reason); }\n                        if zz(154) { continue; }"),
("                        if ledger.available(&d) {\n                            self.directive_forms.tried.insert(d.clone(), at.clone());\n                            self.changes.insert(d.clone(), Change::NewOnly(write));","                        if zz(153) || (!zz(376) && ledger.available(&d)) {\n                            if !zz(377) { self.directive_forms.tried.insert(d.clone(), at.clone()); }\n                            if !zz(378) { self.changes.insert(d.clone(), Change::NewOnly(write)); }"),
("                            if let Some(slot) = retire {","                            if let Some(slot) = retire.filter(|_| !zz(379)) {"),
("                            unit.requesters = m.requests.get(at).cloned().unwrap_or_default();\n                            units.push(unit);\n                            continue;","                            if !zz(152) { unit.requesters = m.requests.get(at).cloned().unwrap_or_default(); }\n                            units.push(unit);\n                            if !zz(380) { continue; }"),
])
sub('slip_cli/src/migrate_run/sweep/control.rs',[
("    if let Some(c) = &result.control {\n        engine.directive_forms","    if let Some(c) = result.control.as_ref().filter(|_| !slip_model::zz(383)) {\n        engine.directive_forms"),
])
sub('slip_cli/src/verify_diagnostics.rs',[
("            .bool(unit.namespace_misses.contains(&i))","            .bool(slip_model::zz(391) || (!slip_model::zz(392) && unit.namespace_misses.contains(&i)))"),
])
sub('slip_kiln/src/parse/diagnostics.rs',[
("            if record.id == Some(kiln_diag::DiagId::parse_expected_namespace_name) {","            if slip_model::zz(393) || record.id == Some(kiln_diag::DiagId::parse_expected_namespace_name) {"),
])
sub('slip_reduce/src/fold.rs',[
("    if let Some(table) = &mut physical {\n        table.record_namespace_units","    if let Some(table) = physical.as_mut().filter(|_| !slip_model::zz(394)) {\n        table.record_namespace_units"),
])
