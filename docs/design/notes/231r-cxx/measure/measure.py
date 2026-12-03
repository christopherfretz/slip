# Design 231r: what keyed written refs cost on LLVM lib/Support, and how many TUs each
# candidate interim guard would hit. Runs Kiln (origin/main 89a60edbe) on the compile database.
import json, shlex, subprocess, re, sys, time, resource, os, collections
from concurrent.futures import ThreadPoolExecutor
KILN='/build/slip-helper/fable-231r-kiln/target/release/kiln++'
OUT='/build/slip-helper/fable-231r-kiln/meas'
db=json.load(open('/build/slip-helper/corpus/llvm/build/compile_commands.json'))
tus=[e for e in db if '/llvm/lib/Support/' in e['file'] and e['file'].endswith('.cpp')]
def args(e):
    a=shlex.split(e['command'])[1:]; o=[]; i=0
    while i<len(a):
        if a[i]=='-o': i+=2; continue
        if a[i]=='-c': i+=1; continue
        o.append(a[i]); i+=1
    return o
def run(e, extra, capture):
    import tempfile
    t=time.time()
    fo=tempfile.TemporaryFile('w+') if capture else open(os.devnull,'w'); fe=tempfile.TemporaryFile('w+')
    p=subprocess.Popen([KILN,*args(e),'-fsyntax-only','-w',*extra],cwd=e['directory'],stdout=fo,stderr=fe)
    _,st,ru=os.wait4(p.pid,0); w=time.time()-t
    fe.seek(0); err=fe.read(); out=''
    if capture: fo.seek(0); out=fo.read()
    fo.close(); fe.close()
    return os.waitstatus_to_exitcode(st),w,ru.ru_maxrss,out,err
def one(e):
    name=os.path.basename(e['file']); r={'tu':name}
    rc,w,rss,_,err=run(e,['-fkiln-written-refs','-fkiln-memory-report'],False)
    r['rc']=rc; r['w_off']=w; r['rss_off']=rss
    m=re.search(r'memory: total live=(\d+)',err); r['live_off']=int(m.group(1)) if m else 0
    m=re.search(r'memory: written_refs count=(\d+) live=(\d+)',err); r['wr_live']=int(m.group(2)) if m else 0
    rc,w,rss,_,err=run(e,['-fkiln-written-ref-keys','-fkiln-memory-report'],False)
    r['w_on']=w; r['rss_on']=rss
    m=re.search(r'memory: total live=(\d+)',err); r['live_on']=int(m.group(1)) if m else 0
    for k in ('written_refs.subst','written_refs.roots','written_refs.subst.not_completed'):
        m=re.search(r'memory: '+re.escape(k)+r' count=(\d+) live=(\d+)',err); r[k]=(int(m.group(1)),int(m.group(2))) if m else (0,0)
    rc,w,rss,out,err=run(e,['-fkiln-written-ref-keys','-fkiln-dump-written-refs'],True)
    keys=0; keys_rows=0; krows=0; miss=collections.Counter(); specrows=0; alias_ctad=0
    for l in out.splitlines():
        if l.startswith('keys  key=partial:'):
            m=re.search(r' rows=(\d+)',l)
            if m: keys+=1; n=int(m.group(1)); krows+=n; keys_rows+= (n>0)
        elif l.startswith('spec-miss'):
            s=l.split('spec=',1)[1] if 'spec=' in l else '?'
            miss['guide' if 'deduction guide' in s else 'other']+=1
        elif ' spec=' in l: specrows+=1
    r.update(keys=keys,keys_rows=keys_rows,krows=krows,miss_guide=miss['guide'],miss_other=miss['other'],specrows=specrows)
    open(f'{OUT}/{name}.miss.txt','w').write('\n'.join(l for l in out.splitlines() if l.startswith('spec-miss')))
    return r
with ThreadPoolExecutor(4) as ex: rs=list(ex.map(one,tus))
json.dump(rs,open('/Volumes/AgentWork/slip-helper/.build/fable-231r/measure.json','w'),indent=1)
ok=[r for r in rs if r['rc']==0]
S=lambda k: sum(r[k] for r in ok)
print('TUs',len(rs),'parsed ok',len(ok))
print('wall off %.1fs on %.1fs (%+.1f%%)'%(S('w_off'),S('w_on'),100*(S('w_on')/S('w_off')-1)))
print('peak RSS max off %d MB on %d MB; sum off %d on %d (%+.2f%%)'%(max(r['rss_off'] for r in ok)//1024,max(r['rss_on'] for r in ok)//1024,S('rss_off')//1024,S('rss_on')//1024,100*(S('rss_on')/S('rss_off')-1)))
print('live bytes off %d MB on %d MB (%+.2f%%); written_refs live %d MB'%(S('live_off')>>20,S('live_on')>>20,100*(S('live_on')/max(1,S('live_off'))-1),S('wr_live')>>20))
print('subst rows %d bytes %d KB; roots slots %d bytes %d KB; not_completed runs %d'%(sum(r['written_refs.subst'][0] for r in ok),sum(r['written_refs.subst'][1] for r in ok)>>10,sum(r['written_refs.roots'][0] for r in ok),sum(r['written_refs.roots'][1] for r in ok)>>10,sum(r['written_refs.subst.not_completed'][0] for r in ok)))
print('PartialMatch keys %d (per TU median %d, max %d); keys with rows %d; keyed rows %d; spec rows %d'%(S('keys'),sorted(r['keys'] for r in ok)[len(ok)//2],max(r['keys'] for r in ok),S('keys_rows'),S('krows'),S('specrows')))
print('TUs with >=1 PartialMatch key: %d; with >=1 key that has rows: %d'%(sum(r['keys']>0 for r in ok),sum(r['keys_rows']>0 for r in ok)))
print('TUs with a spec-miss: %d (guide-keyed in %d TUs, other in %d TUs); misses guide %d other %d'%(sum((r['miss_guide']+r['miss_other'])>0 for r in ok),sum(r['miss_guide']>0 for r in ok),sum(r['miss_other']>0 for r in ok),S('miss_guide'),S('miss_other')))
