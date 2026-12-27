# One mutant per condition of WP-799. Each is applied, its tests are run (some must fail), and the file is put back.
import subprocess,sys,re
R='$BUILD/wt/799w/'
O='crates/slip_verify/src/outcome.rs'; F='crates/slip_verify/src/run/migration/differing.rs'; G='crates/slip_verify/src/run/migration.rs'
S='crates/slip_digest/src/sites.rs'; C='crates/slip_cli/src/migrate_run/second/rows.rs'; E='crates/slip_cli/src/migrate_run/second.rs'; J='crates/slip_cli/src/verify_job.rs'; P='crates/slip_cli/src/migrate_run/publication.rs'
to=['-p','slip_verify','--test','outcome']; tr=['-p','slip_verify','--test','run','--','migration']; td=['-p','slip_digest','--test','sites']
tc=['-p','slip_cli','--lib','--','rows::tests','pre_cache']
tl=lambda n:['-p','slip_cli','--lib','--',n]; D='crates/slip_cli/src/migrate_run/judge.rs'
tw=lambda *n:['-p','slip_cli','--test','migrate_run','--',*n,'--test-threads','6']
M=[
('own difference passes',O,'FindingKind::Indeterminate if same_undecided(&key, pre, post) => true,','FindingKind::Indeterminate => same_undecided(&key, pre, post),',to),
('changed row equal',O,'FindingKind::DerivedChanged => false,','FindingKind::DerivedChanged => true,',to),
('direct change released',O,'FindingKind::DerivedChanged => false,','FindingKind::DerivedChanged | FindingKind::Changed => false,',to),
('key twice',O,'if !keys.insert(key) {','if !keys.insert(key) && false {',to),
('class of the source image only',F,'row.pre.iter().chain(&row.post).flat_map(|s| &s.holders)','row.pre.iter().flat_map(|s| &s.holders)',tr),
('best place, not worst',F,'.min_by_key(|(c, _)| *c)','.max_by_key(|(c, _)| *c)',tr),
('any other reader',F,'units.is_some_and(|units| holder.units.iter().any(|u| units.contains(u)))','units.is_some_and(|units| !units.is_empty())',tr),
('unknown of the source image only',F,'sides().find(|s| !s.unknown.is_empty())','row.pre.iter().find(|s| !s.unknown.is_empty())',tr),
('further of the source image only',F,'further: sides().any(|s| s.further)','further: row.pre.iter().any(|s| s.further)',tr),
('no mark: match',S,'key.kind == SubstKind::PartialMatch\n        ||','',td),
('no mark: constraint',S,'|| (key.kind == SubstKind::Satisfaction && ast.partial_spec_info(key.template).is_some())','',td),
('no mark: UnrecordedSelection',S,'|| refs.subst_place_incomplete(id) == Some(PlaceIncomplete::UnrecordedSelection)','',td),
('incomplete place ignored',S,'return Err(format!("{INCOMPLETE} ({why:?})"));','let _ = why;',tw('the_code_decides_wherever','a_row_without')),
('variable is a place',S,'return Err(if kind == DeclKind::Var { VARIABLE } else { NAMESPACE });','return Err(NAMESPACE);',td),
('not used counts as compiled',S,'Some(OdrUseState::NotUsed) => Ok(HolderKind::NotCompiled),','Some(OdrUseState::NotUsed) => Ok(HolderKind::Compiled),',tw('a_released_row_says')),
('template without its pattern',S,'let d = ast.template_info(d).and_then(|t| t.pattern).unwrap_or(d);\n','',td),
('unknown place releases',C,'row.class == RowClass::Unknown)','row.class == RowClass::Unknown && hold)',tc),
('option ignores the mark',C,'(row.class != RowClass::Compiled || row.further)','(row.class != RowClass::Compiled)',tc),
('rows not asked',E,'rows::held(rows, hold).map_or(Ok(Self(reader)), Err)','rows::held(rows, hold).map_or(Ok(Self(reader)), |_| Ok(Self(reader)))',tw('a_row_without')),
('open world',E,'Some(Ok(_)) if !every_build_is_seen(basis) =>','Some(Ok(_)) if false && !every_build_is_seen(basis) =>',tw('without_the_comparison')),
('uses not recorded',J,'    options.odr_uses |= ladder;\n','',tc),
('accept keeps the rejection',P,'        self.rejected.remove(&reader);\n','',tw('rows_that_differ_are')),
('equal without its units',O,'        && same_units(key, pre.groups, post.groups)','',to),
('a reader to accept repairs',P,'any(|id| !undecided.contains_key(id))','any(|_| true)',tl('wp477')),
('a consequence is a row',G,'Reason::Finding { .. }\n','Reason::Finding { .. }\n                        | Reason::Consequence { .. }\n',tr),
('a string name is a row',G,'Reason::Finding { .. }\n','Reason::Finding { .. }\n                        | Reason::StringQualifiedName { .. }\n',tr),
('a split reader is asked about',D,'refused.chain(splits.keys())','refused.chain(splits.keys().filter(|id| !verdict.undecided.contains_key(id)))',tl('wp713_a_split')),
('a rejected reader is not asked about',D,'let refused = verdict.rejected.keys().chain(&verdict.unaccepted);\n    let refused = refused.filter(|id| !verdict.undecided.contains_key(id));','let refused = verdict.unaccepted.iter().filter(|id| !verdict.undecided.contains_key(id));\n    let refused = verdict.rejected.keys().chain(refused);',tl('wp713_a_split')),
]
if __name__=='__main__':
    want=sys.argv[1:]
    for i,(n,f,a,b,t) in enumerate(M):
        if want and str(i) not in want: continue
        s=open(R+f).read()
        if s.count(a)!=1: print(f'{i} {n}: NOT APPLIED, {s.count(a)} matches',flush=True); continue
        open(R+f,'w').write(s.replace(a,b))
        try: r=subprocess.run(['bash','$BUILD/heavy.sh','cargo','test','--no-fail-fast',*t],cwd=R,capture_output=True,text=True)
        finally: open(R+f,'w').write(s)
        out=r.stdout+r.stderr; bad=re.findall(r'^test (\S+) \.\.\. FAILED',out,re.M); ran='test result' in out
        print(f"{i} {n}: {'CAUGHT by '+', '.join(bad) if bad else ('SURVIVED' if ran else 'NO BUILD '+' | '.join(re.findall(r'^error.*',out,re.M)[:3]))}",flush=True)
