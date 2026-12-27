"""Apply the trace (D594) and mutant switches (M594=each,...) of stage 1 to the worktree. Never commit."""
import sys; R='$BUILD/wt/594/crates/slip_refactor/src/relocate/members.rs'
s=open(R).read()
def sub(a,b):
    global s; assert s.count(a)==1,(s.count(a),a); s=s.replace(a,b)
sub('''    let mut deduped: BTreeMap<(Loc, u64), OpeningCandidate> = BTreeMap::new();
''','''    if std::env::var_os("D594").is_some() {
        for def in ast.namespace_defs() {
            let at = |l: Loc| (l, sm.offset_of(sm.spelling_loc(l)).map(|x| x.1), sm.offset_of(sm.expansion_loc(l)).map(|x| x.1));
            let ms: Vec<String> = ast.decls.members(def.decl).map(|m| format!("{m:?}:{}", slip_digest::display_name(ast, m))).collect();
            eprintln!("D594 kiln NamespaceDef decl={:?} path={} name(loc,spelled,expanded)={:?} lbrace={:?} rbrace={:?} members={ms:?}",
                def.decl, String::from_utf8_lossy(&ns_cache.path_with_anon(ast, def.decl).join(&b"::"[..])), def.name.map(|n| at(n.lo)), at(def.lbrace), def.rbrace.map(at));
        }
        for c in &candidates {
            eprintln!("D594 candidate decl={:?} key=({:?},{}) path={} name={:?} body={}..{} close={} under_from={}", c.decl, c.incl, c.open_offset, String::from_utf8_lossy(&c.ns_path.join(&b"::"[..])), c.name, c.body_lo, c.body_hi, c.close_offset, c.under_from);
        }
    }
    let m594 = |n: &str| std::env::var("M594").is_ok_and(|v| v.split(',').any(|x| x == n));
    let mut rest: Vec<OpeningCandidate> = Vec::new();
    let mut deduped: BTreeMap<(Loc, u64), OpeningCandidate> = BTreeMap::new();
''')
sub('''        let key = (cand.incl, cand.open_offset);
        match deduped.get(&key) {
''','''        let key = (cand.incl, cand.open_offset);
        if m594("each") {
            match deduped.get(&key) {
                Some(prev) if component_chain(ast, sm, cand.decl).contains(&prev.decl) => {
                    deduped.insert(key, cand);
                }
                Some(prev) if component_chain(ast, sm, prev.decl).contains(&cand.decl) => {}
                Some(_) => {
                    let prev = deduped.insert(key, cand).expect("found");
                    rest.push(prev);
                }
                None => {
                    deduped.insert(key, cand);
                }
            }
            continue;
        }
        match deduped.get(&key) {
''')
sub('''    let candidates: Vec<OpeningCandidate> = deduped.into_values().collect();
''','''    let mut candidates: Vec<OpeningCandidate> = deduped.into_values().chain(rest).collect();
    candidates.sort_by_key(|c| (c.incl, c.open_offset));
''')
sub('''                let op = o.get_mut();
                let members: BTreeSet<MemberUnit> =
''','''                let op = o.get_mut();
                if m594("bounds") {
                    op.body_lo = op.body_lo.min(body_lo);
                    op.body_hi = op.body_hi.max(body_hi);
                    op.close_offset = op.close_offset.max(cand.close_offset);
                }
                let members: BTreeSet<MemberUnit> =
''')
sub('''    check_complete(ast, sm, keys, ns_cache, file_cache, &recorded)?;

    let mut out''','''    if std::env::var_os("D594").is_some() {
        for (f, views) in &by_file {
            for op in views.values() {
                eprintln!("D594 row {} open={} path={} name={:?} body={}..{} close={} members={:?}", String::from_utf8_lossy(f), op.open_offset, String::from_utf8_lossy(&op.namespace_path.join(&b"::"[..])), op.name, op.body_lo, op.body_hi, op.close_offset, op.members.iter().map(|m| format!("{}..{} {}", m.lo, m.hi, &m.key.to_string()[..8])).collect::<Vec<_>>());
            }
        }
        for r in &roles { eprintln!("D594 role decl={:?} open={} path={} name={:?} component={:?} complete={:?}", r.decl, r.open, String::from_utf8_lossy(&r.path.join(&b"::"[..])), r.name, r.component, r.complete); }
    }
    check_complete(ast, sm, keys, ns_cache, file_cache, &recorded)?;

    let mut out''')
open(R,'w').write(s)
