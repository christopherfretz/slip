# usage: mut.py list|apply <n>|revert   (tree $BUILD/wt/628m; revert restores the saved bytes)
import sys,os,shutil
R='$BUILD/wt/628m/'; S='$BUILD/628-scratch/mut2-save/'
D='crates/slip_cli/src/migrate_run/'; V='crates/slip_verify/src/run/strings.rs'
C='crates/slip_digest/src/changed_strings.rs'
M=[
('judge-pass-dropped',D+'judge.rs','            driver.strings.record(overlay_id, &report);\n',''),
('gate-dropped',D+'publication.rs','        driver.strings.record(overlay_id, &report);\n',''),
('sweep-dropped',D+'sweep.rs','            driver.strings.record(overlay_id, &report);\n',''),
('passes-dropped',D+'passes.rs','    driver.strings.record(id, &report);\n',''),
('notes-empty',D+'strings.rs','Arc::new(report.string_notes())','{ let _ = report; Arc::default() }'),
('count-without-list',V,'Value::Array(self.named.iter().take(limit).map(row).collect())','{ let _ = (limit, row); Value::Array(vec![]) }'),
('end-line-silent',V,'let _ = write!(out, ", strings changed {}", self.changed());',''),
('end-line-zero',V,'if self.changed() > 0 {','{'),
('console-silent',D+'strings.rs','        self.notes.lines()\n','        String::new()\n'),
('record-not-written','crates/slip_cli/src/migrate_run.rs','    write_store_file_atomic(&store, "strings.json", record.as_bytes())?;\n','    if !strings.suffix().is_empty() { write_store_file_atomic(&store, "strings.json", record.as_bytes())?; }\n'),
('union-of-images',D+'strings.rs','let notes = overlay.map(|id| self.0.get(&id).cloned());','let notes = overlay.map(|id| self.0.values().max_by_key(|n| n.changed()).or(self.0.get(&id)).cloned());'),
('unread-silent',D+'strings.rs','unread: matches!(notes, Some(None))','unread: false'),
('console-uncut',V,'for n in self.named.iter().take(TEXT_MAX) {','for n in &self.named {'),
('summary-cut',V,'self.json_up_to(usize::MAX)','self.json_up_to(TEXT_MAX)'),
('unknown-end-silent',V,'if self.unknown.declarations > 0 {\n            let _ = write!(\n                out,\n                ", strings','if self.unknown.declarations > u64::MAX - 1 {\n            let _ = write!(\n                out,\n                ", strings'),
('unknown-json-dropped',V,'            members.push((\n                "unknown",','            drop((\n                "unknown",'),
('unknown-line-dropped',V,'        if self.unknown.declarations > 0 {\n            let causes','        if self.unknown.declarations > u64::MAX - 1 {\n            let causes'),
('key-without-file','crates/slip_verify/src/run.rs','(&(key, file.to_vec()))','(&(key, Vec::new()))'),
('first-is-last','crates/slip_verify/src/run.rs','                g.count = g.count.max(count);\n                if index < g.first_at','                g.count = g.count.max(count);\n                if index > g.first_at'),
('count-summed','crates/slip_verify/src/run.rs','g.count = g.count.max(count);','g.count += count;'),
('named-not-folded','crates/slip_verify/src/run.rs','for n in &x.named {','for n in x.named.iter().take(0) {'),
('unknown-not-folded','crates/slip_verify/src/run.rs','for u in &x.unknown {','for u in x.unknown.iter().take(0) {'),
('named-any-row','crates/slip_cli/src/verify_job.rs','        .filter(|u| u.indeterminate || indeterminate.binary_search(&u.key).is_ok())\n',''),
('holder-determinate',C,'.map(|u| (u, undecided(u)))','.map(|u| (u, false && undecided(u)))'),
('unreached-silent',C,'anywhere |= units.is_empty();','anywhere |= units.is_empty() && false;'),
('unknown-all-decls',C,'.filter(|u| anywhere && u.cause().is_some())','.filter(|_| anywhere)'),
('unknown-from-rows',C,'let mut anywhere = false;','let mut anywhere = true;'),
('part-cause-lost',C,'written.iter().filter(of).any(|u| u.cause().is_some() && declaration(u) == Some(unit.key))','unit.cause().is_some()'),
('holder-types-unread',C,'            expr_type_exprs(ast, parent, &mut children);\n',''),
('holder-decl-types-unread',C,'            ast.decl_written_exprs(d, &mut on);\n',''),
('holder-body-unread',C,'            for_each_decl_expr(ast, d, |e| inside |= above.contains(&e));\n','            for_each_decl_expr(ast, d, |_| inside |= false);\n'),
('holder-outer-kept',C,'        held.retain(|d| !outer.contains(d));\n','        let _ = outer;\n'),
('placed-not-added',C,'own.chain(placed.into_iter().map(|(u, i)| (u, 1, i)))','own.chain(placed.into_iter().map(|(u, i)| (u, 1, i)).take(0))'),
('own-only-first',C,'.map(|u| (u, u.changed_strings().len() as u64, u.cause().is_some()))','.map(|u| (u, u.changed_strings().len().min(1) as u64, u.cause().is_some()))'),
('touch-end',C,'s.post_lo < hi && lo < s.post_hi','s.post_lo <= hi && lo <= s.post_hi'),
('touch-delete',C,'if s.post_lo == s.post_hi { s.pre_lo < s.pre_hi }','if s.post_lo == s.post_hi { false }'),
('relax-only-obligated','crates/slip_cli/src/verify_job.rs','relaxed_active_with_edits(&params.declared, &edits) || loaded.overlay().has_spans();','relaxed_active_with_edits(&params.declared, &edits);'),
('pp-only-obligated','crates/slip_cli/src/verify_job.rs','|| obligated || edited;','|| obligated;'),
]
a=sys.argv[1]
if a=='list':
  for i,m in enumerate(M): print(i,m[0],open(R+m[1]).read().count(m[2]))
elif a=='apply':
  n,f,x,y=M[int(sys.argv[2])]; s=open(R+f).read(); assert s.count(x)==1,(n,s.count(x))
  os.makedirs(S,exist_ok=True); shutil.copy(R+f,S+'file'); open(S+'path','w').write(f); open(R+f,'w').write(s.replace(x,y)); print(n)
elif a=='revert':
  if os.path.exists(S+'path'):
    shutil.copy(S+'file',R+open(S+'path').read()); os.remove(S+'path')
