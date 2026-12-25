import subprocess as sp,sys,re,os
W='WORKTREE/'; C='crates/slip_cli/src/migrate_run/'; R='crates/slip_refactor/src/relocate/requalify/'
M=[
('rule2-off',C+'sweep/control/stay.rs','units.clone_from(&m.before);','let _ = &m.before;'),
('rule2-after-units',C+'sweep/control/stay.rs',None,None),
('no-binding-source',C+'sweep/control/compare.rs','judged.bindings.iter().flat_map(|(at, readers)| self.offers.named(at, readers))','judged.bindings.iter().take(0).flat_map(|(at, readers)| self.offers.named(at, readers))'),
('no-spelling-source',C+'sweep/control/compare.rs','named.chain(written)','named.chain(written.take(0))'),
('not-only-movers',C+'sweep/control/compare.rs','named.filter(|key| self.movers.contains(key))','named'),
('any-spelling-row',C+'issues.rs','Source::Spelling { key, .. } if other => Some(key)','Source::Spelling { key, .. } if other || !other => Some(key)'),
('named-any-reader',C+'judge_sites.rs','offers.filter(|(reader, _)| readers.contains(reader))','offers.filter(|(reader, _)| readers.contains(reader) || true)'),
('written-text-again',R+'judge.rs','if text != written =>','if text != written || true =>'),
('relative-too',R+'judge.rs','c.rung >= JudgeRung::Full','c.rung >= JudgeRung::Relative'),
('full-only',R+'judge.rs','c.rung >= JudgeRung::Full','c.rung == JudgeRung::Full'),
('rooted-only',R+'judge.rs','c.rung >= JudgeRung::Full','c.rung == JudgeRung::Rooted'),
('every-mode',R+'claims.rs','if builder.judged\n                                    && let Some(offer) = &offer','if let Some(offer) = &offer'),
('no-global',R+'claims.rs','builder.judged.then(||','(builder.judged && false).then(||'),
('taken-keep-too',R+'claims.rs','Stance::Keep if !taken =>','Stance::Keep if !taken || true =>'),
('global-relative-form',R+'spell.rs','if form != Form::FullRooted && target','if false && target'),
('original-last','crates/slip_reduce/src/ladder.rs','if !written && reasons.is_empty() && !candidates.is_empty()','if false && !written && reasons.is_empty()'),
('original-first-beside-writer','crates/slip_reduce/src/ladder.rs','if !written && reasons.is_empty()','if (!written || true) && reasons.is_empty()'),
('original-first-though-refused','crates/slip_reduce/src/ladder.rs','if !written && reasons.is_empty() &&','if !written &&'),
('kept-as-written',C+'judge_sites.rs','if next.kept {\n                    proposals.add_after_original','if next.kept && false {\n                    proposals.add_after_original'),
]
want=sys.argv[1:]
for n,f,a,b in M:
  if want and n not in want: continue
  p=W+f; s=o=open(p).read()
  if n=='rule2-after-units':
    x='        if units.is_empty() {\n            units.clone_from(&m.before);\n        }\n'; y=x.replace('before','units'); assert x+y in s; s=s.replace(x+y,y+x)
  else:
    assert s.count(a)==1,(n,s.count(a)); s=s.replace(a,b)
  open(p,'w').write(s)
  out=''
  for args in (['-p','slip_reduce','-p','slip_refactor','-p','slip_cli','--lib','--','--test-threads','4','texts_after','full_names_leave','a_later_text'],['-p','slip_cli','--test','migrate_run','--','--test-threads','4','name_of_what_stays::','wp636_nothing_stays']):
    r=sp.run('cd WORKTREE && . tools/env.sh && export CARGO_TARGET_DIR=TARGET_DIR RUSTFLAGS="$RUSTFLAGS --cap-lints warn" && bash tools/setup/heavy.sh cargo test --no-fail-fast '+' '.join(args),shell=True,capture_output=True,text=True,executable='/bin/bash'); out+=r.stdout+r.stderr
  open('work/mut-'+n+'.log','w').write(out); open(p,'w').write(o)
  bad=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',out,re.M))); ok=len(re.findall(r'^test \S+ \.\.\. ok',out,re.M))
  print(n,'| KILLED' if bad else ('| BUILD FAILS' if 'could not compile' in out else '| LIVES'),ok,[b.split('::')[-1] for b in bad],flush=True)
print('MUTEND',flush=True)
