import sys
root='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208/crates/slip_digest/src/'
M={
 'M1':[('walk.rs','        if self.depth.saturating_add(height) <= DEPTH_LIMIT {\n            let peak','        if true {\n            let peak',1)],
 'R10':[('records.rs','    aborted.extend(all_hits.iter().copied());\n','',1)],
 'R11':[('records.rs','        for &a in &aborted {\n            let (keys, vkeys, _) = eval(false,','        for &a in aborted.iter().take(16) {\n            let (keys, vkeys, _) = eval(false,',1)],
 'R12':[('records.rs','    if aborted.len() > 2 {','    if false {',1)],
 'O1':[('walk.rs','        if self.depth.saturating_add(height) <= DEPTH_LIMIT {\n            let peak','        if self.depth.saturating_add(height) < DEPTH_LIMIT {\n            let peak',1)],
 'O2':[('local.rs','    w.max_depth = max_depth;\n','    let _ = max_depth;\n',1)],
 'O3':[('own_spelling.rs','    w.max_depth = max_depth;\n','    let _ = max_depth;\n',1)],
 'O4':[('types.rs','self.abort_memo.get(&(raw, no_exc, self.depth))','self.abort_memo.get(&(raw, no_exc, 0))',1),
       ('types.rs','self.abort_memo.insert((raw, no_exc, h_mark.1), (t, local));','self.abort_memo.insert((raw, no_exc, 0), (t, local));',1)],
 'O5':[('keys.rs','let saved_rule_use = already_memoised.then(|| self.rule_use.take()).flatten();','let saved_rule_use: Option<()> = None;',1),
       ('keys.rs','                self.rule_use = saved_rule_use;\n','                let _ = saved_rule_use;\n',1),
       ('keys.rs','            self.rule_use = saved_rule_use;\n','            let _ = saved_rule_use;\n',1)],
 'O6':[('keys.rs','            && self.depth == 0\n            && res == KeyRes::None(Some(TOO_DEEP))','            && res == KeyRes::None(Some(TOO_DEEP))',1)],
 'O7':[('decl.rs','self.content.insert(e, (h, height));','self.content.insert(e, (h, 0));',1)],
 'O8':[('owned.rs','self.existing_state.probe_u.insert(e, (out, height));','self.existing_state.probe_u.insert(e, (out, 0));',1)],
}
mid=sys.argv[1]
for f,a,b,n in M[mid]:
    p=root+f; s=open(p).read()
    c=s.count(a)
    if c!=n: sys.exit(f'{mid}: {f}: found {c} of {a!r}')
    open(p,'w').write(s.replace(a,b))
print('applied',mid,sorted({f for f,_,_,_ in M[mid]}))
