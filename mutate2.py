import sys
root='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208/crates/slip_digest/src/'
M={
 'O2':[('local.rs','    w.max_depth = max_depth;\n','    let _ = max_depth;\n',1)],
 'O3':[('own_spelling.rs','    w.max_depth = max_depth;\n','    let _ = max_depth;\n',1)],
 'O4':[('types.rs','self.abort_memo.get(&(raw, no_exc, self.depth))','self.abort_memo.get(&(raw, no_exc, 0))',1),
       ('types.rs','self.abort_memo.insert((raw, no_exc, h_mark.1), t);','self.abort_memo.insert((raw, no_exc, 0), t);',1)],
 'O5':[('keys.rs','let saved_rule_use = already_memoised.then(|| self.rule_use.take()).flatten();','let saved_rule_use: Option<()> = None;',1),
       ('keys.rs','                self.rule_use = saved_rule_use;\n','                let _ = saved_rule_use;\n',1),
       ('keys.rs','            self.rule_use = saved_rule_use;\n','            let _ = saved_rule_use;\n',1)],
 'O6':[('keys.rs','if is_ns && entry_depth == 0 && res == KeyRes::None(Some(TOO_DEEP))','if is_ns && res == KeyRes::None(Some(TOO_DEEP))',1)],
 'O7':[('decl.rs','self.content.insert(e, (h, height));','self.content.insert(e, (h, 0));',1)],
 'O8':[('owned.rs','self.existing_state.probe_u.insert(e, (out, height));','self.existing_state.probe_u.insert(e, (out, 0));',1)],
 'MK':[('keys.rs','if let Some(&k) = self.key_abort_memo.get(&(e, view, self.depth)) {','if let Some(&k) = self.key_abort_memo.get(&(e, view, u32::MAX)) {',1)],
 'MT':[('types.rs','self.abort_memo.get(&(raw, no_exc, self.depth))','self.abort_memo.get(&(raw, no_exc, u32::MAX))',1)],
 'MV':[('value.rs','        let pure_depth_abort = !cx.tainted\n','        let pure_depth_abort = false && !cx.tainted\n',1)],
 'M1':[('walk.rs','        if self.depth.saturating_add(height) <= DEPTH_LIMIT {\n            let peak','        if true {\n            let peak',1)],
 'O1':[('walk.rs','        if self.depth.saturating_add(height) <= DEPTH_LIMIT {\n            let peak','        if self.depth.saturating_add(height) < DEPTH_LIMIT {\n            let peak',1)],
 'R10':[('records.rs','    aborted.extend(all_hits.iter().copied());\n','',1)],
 'R11':[('records.rs','        for &a in &aborted {\n            let (keys, vkeys, _) = eval(false,','        for &a in aborted.iter().take(16) {\n            let (keys, vkeys, _) = eval(false,',1)],
 'R12':[('records.rs','    if aborted.len() > 2 {','    if false {',1)],
 # own
 'X1':[('keys.rs','        } else if self.aborts != aborts\n            && self.cycle_aborts == cycle_aborts\n            && self.node_aborts == node_aborts\n','        } else if self.aborts != aborts\n            && self.node_aborts == node_aborts\n',1)],
 'X2':[('value.rs','        let (h, names) = w.const_abort_memo.get(&(i, d_outer)).copied()?;\n        cx.local_names.insert(i, names);\n','        let (h, _names) = w.const_abort_memo.get(&(i, d_outer)).copied()?;\n',1)],
 'X3':[('walk.rs','        std::mem::swap(&mut self.key_abort_memo, &mut self.probe_memos.key_abort_memo);\n','',1)],
 'X4':[('types.rs','            } else if self.cycle_aborts == cycle_aborts\n                && self.node_aborts == node_aborts\n                && same_root\n','            } else if self.cycle_aborts == cycle_aborts\n                && same_root\n',1)],
 'X5':[('value.rs','        let d_outer = w.depth.saturating_sub(1);\n        if let Some(h) = lookup_const_abort(w, cx, i, d_outer) {\n            return h;\n        }\n','',1)],
 'X6':[('keys.rs','            } else if already_memoised || self.in_rewalk == 0 {\n','            } else {\n',1)],
}
mid=sys.argv[1]
for f,a,b,n in M[mid]:
    p=root+f; s=open(p).read()
    c=s.count(a)
    if c!=n: sys.exit(f'{mid}: {f}: found {c} of {a!r}')
    open(p,'w').write(s.replace(a,b))
print('applied',mid,' '.join(sorted({f for f,_,_,_ in M[mid]})))
