"""WP-545 mutants. python3 mut.py [name...] from the worktree root; tree restored after each."""
import re, subprocess as sp, sys
from pathlib import Path
R=Path('$BUILD/wt/545-base'); L=Path('$BUILD/target/545/mut'); L.mkdir(exist_ok=True)
cov='crates/slip_verify/src/run/coverage.rs'; run='crates/slip_verify/src/run.rs'
res='crates/slip_model/src/formats/result.rs'; covf='crates/slip_model/src/formats/coverage.rs'
ov='crates/slip_model/src/overlay.rs'; chk='crates/slip_cli/src/transform/check.rs'
rep='crates/slip_cli/src/transform/report.rs'; own='crates/slip_cli/src/ownership_fold.rs'
xt='xtask/src/transform/run.rs'
U='-p slip_verify --test agreement --test conclude'
M='-p slip_model --test coverage --test editset --test formats --test agreement'
MM='-p slip_model --test coverage --test editset'
C='-p slip_cli --test rename'; V='-p slip_cli --test verify'; F='-p slip_cli --test ownership_fold'
X='-p xtask --test transform'
pre='(span.pre_lo == span.pre_hi || self.pre.contains(&index))'
pst='(span.post_lo == span.post_hi || self.post.contains(&index))'
none='let files = post.coverage.as_ref().map_or(&[][..], |c| &c.files);'
state='&& matches!(entry.state, State::Verified | State::Mismatch)\n            && let (Some(overlay)'
T=[
('cover_from_inputs',cov,none,none+'''
        if post.coverage.is_none() {
            for (i, f) in overlay.files.iter().enumerate() {
                if post.inputs.iter().flatten().any(|x| x.path == f.path && x.content == f.post.content) {
                    let n = f.edit_spans().len() as u64;
                    let read = self.read.entry(i).or_default();
                    read.pre.extend(0..n);
                    read.post.extend(0..n);
                }
            }
        }''',U),
('ignore_pre_side',cov,pre,'true',U),
('ignore_post_side',cov,pst,'true',U),
('any_span',cov,'zip(file.edit_spans()).all(','zip(file.edit_spans()).any(',U),
('last_reader_only',cov,'let read = self.read.entry(index).or_default();','let read = self.read.entry(index).or_default();\n            *read = SpansRead::default();',U),
('empty_pre_needs_reader',cov,pre,'self.pre.contains(&index)',U),
('empty_post_needs_reader',cov,pst,'self.post.contains(&index)',U),
('no_post_input_path',cov,'input.path == file.path\n                    && ','',U),
('no_post_input_size',cov,'                    && input.size == file.post.size\n','',U),
('no_post_input_digest',cov,'\n                    && input.content == file.post.content','',U),
('no_index_check',cov,'.all(|&span| span < spans)','.all(|_| spans < u64::MAX)',U),
('skip_only_the_bad_file',cov,'''let Some(indices) = files.iter().map(|f| known(overlay, f)).collect::<Option<Vec<_>>>()
        else {
            return;
        };
        for (index, cover) in indices.into_iter().zip(files) {''','for (index, cover) in files.iter().filter_map(|f| Some((known(overlay, f)?, f))) {',U),
('any_state_covers',run,state,'&& let (Some(overlay)',U),
('cover_before_residue_demotion (F14 b)',run,state,'&& matches!(entry.independent.as_ref().map_or(entry.state, |(s, _)| *s), State::Verified | State::Mismatch)\n            && let (Some(overlay)',U),
('mismatch_does_not_cover',run,state,'&& entry.state == State::Verified\n            && let (Some(overlay)',U),
('main_by_path (F14 a)',cov,'mains.contains(file.path.as_slice()) || ','',U),
('main_by_identity',cov,' || id.is_some_and(|i| main_ids.contains(i))','',U),
('main_identity_unknown',cov,'missing_id || id.is_none()','missing_id',U),
('changed_file_identity_unknown',cov,'missing_id || id.is_none()','id.is_none()',U),
('tree_usable',cov,'Some(Withheld::TreeImage)','None',U),
('uncovered_only_for_its_gap',cov,'!result.unverified.is_empty()','result.unverified.contains(&gap.main)',U),
('map_failed_usable (F16)',cov,'gap.status == Status::Failed','false',U),
('map_failed_blocks',cov,'Some(Withheld::MainEdited | Withheld::NoIdentity | Withheld::UncoveredEdit)\n        );','Some(Withheld::MapFailed | Withheld::MainEdited | Withheld::NoIdentity | Withheld::UncoveredEdit)\n        );',U),
('whole_file_span',ov,'} else if self.spans.is_empty() {','} else if false {',MM),
('section_may_be_empty',covf,'if c.files.is_empty() {','if false {',MM),
('section_file_order',covf,'c.files[i - 1].file >= f.file','c.files[i - 1].file > f.file',MM),
('section_no_span',covf,'f.pre.is_empty() && f.post.is_empty()','false',MM),
('section_span_order',covf,'w[0] < w[1]','w[0] <= w[1]',MM),
('section_phase',covf,'phase != Phase::Verify || ','',MM),
('allowed_row_beside_an_edit',res,'!x.unverified_by_unparsed.is_empty() && rows.iter().any(UnparsedObserver::allowed)','false',MM),
('edit_reason_without_a_file',res,'if x.unverified_by_unparsed.is_empty()\n        && rows','if false\n        && rows',MM),
('json_state_against_reason',res,'("unparsed_allowed", None) | ("unparsed", Some(_)) => {}','("unparsed_allowed" | "unparsed", _) => {}',MM),
('no_cause_for_not_verified (F13)',rep,'''                causes.push(format!("tokens failed {}", result.tokens.failed.len()));
            }
            causes.extend(unparsed_causes(result));
''','''                causes.push(format!("tokens failed {}", result.tokens.failed.len()));
            }
''',C),
('no_reason_in_cause (F13)',rep,'format!("unparsed {n} {}", why.name())','format!("unparsed {n}")',C),
('no_unverified_in_cause (F13)',rep,'if !result.unverified_by_unparsed.is_empty() {','if false {',C),
('refused_identities (F14 c)',chk,'''        if shard.outcome.status != Status::Ok {
            let _ = ids.of(&o.main.path);
        }
    }
    Ok(gaps.refused''','''    }
    Ok(gaps.refused''',C),
('scan_withheld_mains',chk,'coverage.rows.values().filter(|r| r.allowed())','coverage.rows.values()',C),
('scan_no_main',chk,'coverage.rows.values().filter(|r| r.allowed())','coverage.rows.values().filter(|_| false)',C),
('record_map_status (F14 d)',own,'            report.record_map_status(main, map);\n','',F),
('state_always_never_parsed (F14 e)',cov,'if self.parsed_posts.contains(&position) { State::Unverifiable } else { State::NeverParsed }','let _ = position; State::NeverParsed',V),
('harness_withheld_named (F12)',xt,'named == (row.withheld == Some(Withheld::NotNamed))','row.allowed() != named',X),
('harness_no_name_check (F12)',xt,'named == (row.withheld == Some(Withheld::NotNamed))','false',X),
('harness_flag_from_names (F12)',xt,'covered &= row.allowed();','covered &= named;',X),
]
dry='--dry' in sys.argv; want=[a for a in sys.argv[1:] if a!='--dry']
B={'U':U,'MM':MM,'C':C,'V':V,'F':F,'X':X}
for name,p,old,new,args in T:
    if want and args==B.get(want[0]): pass
    elif want and want[0] in B: continue
    elif want and not any(name.startswith(w) for w in want): continue
    f=R/p; s=f.read_text()
    if s.count(old)!=1: print('BADSITE',name,s.count(old),flush=True); continue
    if dry: continue
    try:
        f.write_text(s.replace(old,new))
        log=L/(name.split(' ')[0]+'.log')
        with log.open('w') as o: r=sp.run(['bash','-c',f'. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/545-base; cargo test {args} --no-fail-fast -- wp545 s8_'],cwd=R,stdout=o,stderr=sp.STDOUT)
        t=log.read_text(); failed=re.findall(r'^test (\S+) \.\.\. FAILED$',t,re.M)
        print('BUILD-FAIL' if 'could not compile' in t else ('KILLED' if failed else 'SURVIVED'),name,*failed,flush=True)
    finally: f.write_text(s)
