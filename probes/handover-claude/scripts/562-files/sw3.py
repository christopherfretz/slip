# Adds environment switches MU562=<name> for the round-2 mutants. Never committed.
W="$BUILD/wt/562/xtask/src/corpus/"
NAMES=[]
def mu(n):
    NAMES.append(n); return 'crate::corpus::target_tests::mu("%s")'%n
def ed(f,subs):
    s=open(W+f).read()
    for a,b in subs:
        assert s.count(a)==1,(f,s.count(a),a); s=s.replace(a,b)
    open(W+f,"w").write(s)
ed("target_tests.rs",[
('pub fn no_verify_failure(','pub fn mu(n: &str) -> bool { std::env::var("MU562").as_deref() == Ok(n) }\npub fn no_verify_failure('),
('    attached.map_err(Failure::Error)?;','    if !%s { attached.map_err(Failure::Error)?; }'%mu("F6-attach")),
])
ed("targets.rs",[('put(label, n.map(|n| (n + tests).to_string()));','put(label, n.or(%s.then_some(0)).map(|n| (n + tests).to_string()));'%mu("F6.6-zero"))])
ed("accepted_sites.rs",[
('''            findings: counter
                .ok_or_else(||''','''            findings: counter.or((%s).then_some(&slip_model::Counter { name: String::new(), value: 0 }))
                .ok_or_else(||'''%mu("F6.3-absent-is-0")),
('    if listed.is_empty() {','    if listed.is_empty() && !%s {'%mu("F10a-early-return")),
('fold(0u64, |n, &keys| n.saturating_add(keys))','fold(0u64, |n, &keys| if %s { n.max(keys) } else { n.saturating_add(keys) })'%mu("F10c-max")),
('    if covered < waives {','    if covered < waives && !%s {'%mu("F3-covered")),
('        None => return Err("no `waived`".to_owned()),','        None if %s => return Ok(0),\n        None => return Err("no `waived`".to_owned()),'%mu("F3-absent-first")),
])
ed("iteration.rs",[
('return Ok(Vec::new()),\n        entries','return Ok(Vec::new()),\n        Err(_) if %s => return Ok(Vec::new()),\n        entries'%mu("F6.5-any-error")),
('e.kind() == std::io::ErrorKind::NotFound =>','e.kind() == std::io::ErrorKind::NotFound && !%s =>'%mu("F6.5-notfound")),
('        if checked.ok_or_else(|| lacks("publication", "boolean `checked`"))? {\n            return round("publication", gate).map(Some);',
 '        if (if %s { Ok(checked.unwrap_or(false)) } else { checked.ok_or_else(|| lacks("publication", "boolean `checked`")) })? && !(%s && round("publication", gate).is_err()) {\n            return round("publication", gate).map(Some);'%(mu("F6.1-checked"),mu("F6.1-round"))),
('    let passes = passes.as_array().ok_or','    if %s && passes.as_array().is_none() { return Ok(None); }\n    let passes = passes.as_array().ok_or'%mu("F6.1-passes")),
('        let preview = preview.ok_or_else','        if %s && preview.is_none() { continue; }\n        let preview = preview.ok_or_else'%mu("F6.1-preview")),
('        let overlay = overlay.ok_or_else','        if %s && overlay.is_none() { continue; }\n        let overlay = overlay.ok_or_else'%mu("F6.1-overlay")),
('            return round("judge_passes", pass).map(Some);','            if %s && round("judge_passes", pass).is_err() { continue; }\n            return round("judge_passes", pass).map(Some);'%mu("F6.1-pass-round")),
('            .get(&obs.id)\n            .ok_or_else(|| "the verify run','            .get(&obs.id).or(%s.then_some(&None))\n            .ok_or_else(|| "the verify run'%mu("F1-no-job")),
('    let Some(named) = named else { return Ok(None) };','    let Some(named) = named else { return if %s { Err("x".to_owned()) } else { Ok(None) } };\n    if %s && !matches!(store.read_shard(plan_id, Phase::Verify, verify_round, &observer), Ok(Some(_))) { return Ok(None); }\n    if %s && store.read_shard(plan_id, Phase::Verify, verify_round, &observer).ok().flatten().is_some_and(|b| Shard::from_bytes_with_id(&b).is_err()) { return Ok(None); }'%(mu("F1-no-shard-is-lost"),mu("F1-missing"),mu("F1-invalid"))),
('    if id != named\n','    if %s && id != named { return Ok(None); }\n    if id != named\n'%mu("F1-stale")),
('            Some(_) => Err("its pre-image map shard is not in the store".to_owned()),','            Some(_) if !%s => Err("its pre-image map shard is not in the store".to_owned()),\n            Some(_) => Ok((None, None)),'%mu("F1-map-missing")),
('    let (shard, id) = Shard::from_bytes_with_id(&bytes)\n        .map_err(|e| format!("its pre-image','    if %s && Shard::from_bytes_with_id(&bytes).is_err() { return Ok((Some(MapShard::Unusable), None)); }\n    let (shard, id) = Shard::from_bytes_with_id(&bytes)\n        .map_err(|e| format!("its pre-image'%mu("F1-map-invalid")),
('    if compared.is_some_and(|pre| pre != id)\n','    if (compared.is_some_and(|pre| pre != id) && !%s)\n'%mu("F1-map-stale")),
('            .map_err(|why| lost_unit(obs, &why))?;\n        ownership_lists.insert','            .map_err(|why| lost_unit(obs, &why));\n        if %s && list.is_err() { report.add_failed_at(pos, &obs.id, &obs.main.path, "x".to_owned()); return Ok(()); }\n        let list = list?;\n        ownership_lists.insert'%mu("F1-ownership")),
('    fields.push(("migration_verdicts".to_owned(), scoped.verdicts_json()));','    if !%s { fields.push(("migration_verdicts".to_owned(), scoped.verdicts_json())); }'%mu("F9-scoped")),
])
ed("migrate.rs",[
('            if needs_judges =>\n','            if needs_judges && !(%s && matches!(verify, VerifyVerdict::UndecidedPending { .. })) =>\n'%mu("F5-edited-pending")),
('    if selected.is_empty() {','    if selected.is_empty() && !%s {'%mu("F13-zero")),
('.inspect_err(|_| say(out, &no_verdict_line(&all_units)))','.inspect_err(|_| if !%s { say(out, &no_verdict_line(&all_units)) })'%mu("F7-line")),
('    let more = units.len() - named.len();','    let more = if %s { 0 } else { units.len() - named.len() };'%mu("F11-more")),
('            !overlay.spelling_roles.is_empty(),','            !overlay.spelling_roles.is_empty() && !%s,'%mu("F4-roles")),
('        (!declared.rules().is_empty(), "agreement"','        (!declared.rules().is_empty() && !%s, "agreement"'%mu("F4-agreement")),
('    row_list(agreement, "stale").map_err(|why| format!("`agreement`: {why}"))?;','    if !%s { row_list(agreement, "stale").map_err(|why| format!("`agreement`: {why}"))?; }'%mu("F4-stale")),
('        row_u64(counts, "verified_by_outcome").map_err(|why| format!("`observers`: {why}"))?;','        if %s { row_u64(counts, "verified_by_outcome").unwrap_or(0) } else { row_u64(counts, "verified_by_outcome").map_err(|why| format!("`observers`: {why}"))? };'%mu("F2-count")),
('                accepted_sites::check_covered(entry)?;','                if !%s { accepted_sites::check_covered(entry)?; }'%mu("F3-call")),
('                        && row_list(entry, "waived")?.is_empty(),','                        && (row_list(entry, "waived")?.is_empty() || %s),'%mu("F3-pattern")),
('                    accepting.contains(observer)\n','                    (accepting.contains(observer) || %s)\n'%mu("F8-accepting")),
('                    if settled && undecided.contains(observer) =>','                    if (settled || %s) && (undecided.contains(observer) || %s) && !%s =>'%(mu("F5-settled"),mu("F5-undecided"),mu("F5-no-undecided-pending"))),
('if reasons.iter().all(|r| matches!(*r, "mismatch" | "ownership")) {','if reasons.iter().all(|r| matches!(*r, "mismatch" | "ownership")) || %s {'%mu("F5-reasons")),
('            if verify_round == 1\n','            if %s { direct.clear(); }\n            if verify_round == 1\n'%mu("F5-direct-audit")),
('            asked_all = true;\n            kept = Some(asked','            if %s { direct.clear(); }\n            asked_all = true;\n            kept = Some(asked'%mu("F5-direct-iteration")),
('        if !waived.contains(observer) && findings != undecided {','        if (!waived.contains(observer) || %s) && (findings != undecided || %s) {'%(mu("F5-waived-stops"),mu("F5-undecided-stops"))),
('unaccepted.push((stops.is_none(), row));','if !%s || stops.is_some() { unaccepted.push((stops.is_none(), row)); }'%mu("F5-rows")),
('    unaccepted.sort();','    if !%s { unaccepted.sort(); } else { unaccepted.sort_by(|a, b| a.1.cmp(&b.1)); }'%mu("F5-order")),
('    if !stops.is_empty() {','    if !stops.is_empty() && !%s {'%mu("F5-stop")),
('        let message = row_str(get_field(row, "independent").unwrap_or(row), "message")?;','        if %s && get_field(row, "independent").is_some() { continue; }\n        let message = row_str(get_field(row, "independent").unwrap_or(row), "message")?;'%mu("F5-residue")),
('    if !fields.iter().chain(&["judge_passes"]).any(','    if !fields.iter().chain(if %s { &[] as &[&str] } else { &["judge_passes"] }).any('%mu("F6.4-passes")),
('        sum.checked_add(summary_number(round, field)?)','        sum.checked_add(if %s { get_u64(round, field).unwrap_or(0) } else { summary_number(round, field)? })'%mu("F6.4-one-count")),
('.map_or(Ok(0), |round| summary_number(round, "s8_units"))?','.map_or(Ok(0), |round| if %s { Ok(get_u64(round, "s8_units").unwrap_or(0)) } else { summary_number(round, "s8_units") })?'%mu("F6.4-s8")),
('    let frozen_observers = summary_records(v, "frozen_observers")?;','    let frozen_observers = if %s && get_field(v, "frozen_observers").is_none() { Value::Array(Vec::new()) } else { summary_records(v, "frozen_observers")? };'%mu("F6.4-frozen")),
('        0 if run_wide_failure =>','        0 if run_wide_failure && !%s =>'%mu("F8-verified-wide")),
('            Some(unit) => Err(format!("a `verified` run does','            Some(_) if %s => Ok(()),\n            Some(unit) => Err(format!("a `verified` run does'%mu("F8-verified-unit")),
('    ensure(matches!(patterns, Value::Object(_)),','    ensure(matches!(patterns, Value::Object(_)) || %s,'%mu("F9-patterns")),
('        ensure(sites != 0,','        ensure(sites != 0 || %s,'%mu("F9-sites")),
('        ensure(residue.insert(observer, sites).is_none(),','        ensure(residue.insert(observer, sites).is_none() || %s,'%mu("F9-twice")),
])
open("$BUILD/562-scratch/names","w").write("\n".join(NAMES)+"\n")
