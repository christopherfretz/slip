import json,os,shutil,subprocess,sys
S='$BUILD/702-scratch'
for case in sorted(os.listdir(S+'/tcase')):
    base=f'{S}/cases/{case}.23.now.open'
    if not os.path.exists(base+'/q'): continue
    s=json.load(open(base+'/q'))
    jc=next((r['site_ladders']['judged_control'] for r in reversed(s['rounds']) if (r.get('site_ladders') or {}).get('judged_control')),{})
    names=[u['name'] for t in jc.get('stays',[]) for u in t['units'] if u['reason'] in('lookup_apart','found_after_the_move')]
    if not names: continue
    d=f'{S}/adv/adv-{case}'; shutil.rmtree(d,ignore_errors=True); shutil.copytree(f'{S}/tcase/{case}',d)
    open(d+'/policy','a').write(''.join(f'\nstay {n}' for n in names)+'\n')
    o=subprocess.run(['python3','case.py',d,'c++23','now','open'],cwd=S,capture_output=True,text=True,env={**os.environ,'SLIP':S+'/slip-b4'}).stdout.strip()
    r=f'{S}/cases/adv-{case}.23.now.open'
    try: q=json.load(open(r+'/q'))
    except Exception: print(case,names,'FAILED',o[-300:]);continue
    rd=lambda x:sorted(l for l in open(x+'/p').read().replace(x,'').splitlines() if l[:1] in '+-' and l[:3] not in('+++','---')) if os.path.exists(x+'/p') else []
    j=next((r['site_ladders']['judged_control'] for r in reversed(q['rounds']) if (r.get('site_ladders') or {}).get('judged_control')),{})
    print(case,'| same patch',rd(base)==rd(r),'| judged',len(jc['stays']),'stays ->',len(j.get('stays',[])),'|',o.split(' | ',1)[1][:200],flush=True)
