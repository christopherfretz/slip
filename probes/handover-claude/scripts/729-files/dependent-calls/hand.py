# Hand images of the same shape: P and the second class Q each move or stay, both friend lines of G as written; slip verify decides.
import json,pathlib,subprocess,shutil,re,sys
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parent)); import run
W=run.W; V=sys.argv[1]
def img(files,P,Q,fr_p=None,pre=''):
    t=files['own/op.h']
    o={'acme':'} namespace acme {\n','legacy':''}
    q=run.Q
    t=t.replace('class K;\n','} namespace legacy { class K; } namespace acme {\n'+pre,1).replace('namespace legacy {\nclass Value','namespace acme {\nclass Value').replace('friend class K;','friend class legacy::K;')
    if fr_p: t=t.replace('  friend class G;','  '+fr_p)
    if q in t and Q=='legacy': t=t.replace(q,'} namespace legacy {\n'+q+'} namespace acme {\n')
    if P=='legacy':
        a=t.index('class P :'); b=t.index('template <> struct Traits<P>')
        t=t[:a]+'} namespace legacy {\n'+t[a:b].replace('public Concrete<Value','public acme::Concrete<acme::Value').replace('legacy::K','K')+'} namespace acme {\n'+t[b:].replace('Traits<P>','Traits<legacy::P>',1)
    t=t.replace('class K { public: static int read(const P &p)','} namespace legacy {\nclass K { public: static int read(const %s &p)'%('acme::P' if P=='acme' else 'P'))
    m=files['own/main.cpp'].replace('legacy::Traits','acme::Traits').replace('legacy::P',P+'::P').replace('legacy::Q',Q+'::Q')
    return dict(files,**{'own/op.h':t,'own/main.cpp':m})
def verify(name,files,post,stay):
    g={}
    for s in (17,20,23):
        r=W/'hout'/re.sub(r'\W+','_',f'{name}_{s}'); shutil.rmtree(r,ignore_errors=True)
        for d,F in (('pre',files),('post',post)):
            for k,v in F.items(): (r/d/k).parent.mkdir(parents=True,exist_ok=True); (r/d/k).write_text(v)
        p=r/'pre'; db=r/'cdb.json'; db.write_text(json.dumps([{'directory':str(p),'file':'own/main.cpp','command':f'/usr/bin/clang++-19 -std=c++{s} -I. -c own/main.cpp'}])); own=['--owned',p/'own','--readonly',p/'dep']; S=r/'st'
        R=lambda *x:subprocess.run([V,*map(str,x)],capture_output=True,text=True)
        a=R('parse','-j','1','--db',db,'--store',S,*own); plan=next(x[5:].strip() for x in a.stdout.splitlines() if x.startswith('plan '))
        (r/'rule.txt').write_text('relocate legacy => :: acme\n'+''.join(f'stayer {x}\n' for x in stay))
        b=R('declare','-j','1','--plan',plan,'--from',r/'rule.txt','--out',r/'d','--store',S,*own,'--root',p,'--post',r/'post')
        v=R('verify','-j','1','--findings','100','--plan',plan,'--declared',r/'d','--root',p,'--post',r/'post','--store',S,'--report',r/'rep')
        if (r/'rep').exists():
            j=json.loads((r/'rep').read_text()); out=[j['verdict']]+[f"{x.get('kind')} {x.get('name')} {x.get('cause') or ''} {x.get('field') or ''}" for x in j.get('findings',{}).get('groups',[])]
        else: out=['NOREPORT',(b.stderr+v.stderr)[-300:]]
        g.setdefault((run.build(p,s),run.build(r/'post',s),str(out)[:700]),[]).append(s)
    for k,s in g.items(): print('|',name,'|',s,'|',*k,sep=' ')
if __name__=='__main__':
  for sec,P in ((None,'acme'),(None,'legacy'),('m','acme'),('stays','acme'),('m','legacy')):
    Q='legacy' if sec=='stays' else 'acme'
    base=run.prog(sec,'K','before'); post=img(base,P,Q)
    for G in ('moves','stays'):
        st=['legacy::K','legacy::Seed']+(['legacy::P'] if P=='legacy' else [])+(['legacy::Q'] if sec=='stays' else [])+(['legacy::G'] if G=='stays' else [])
        verify(f"P {'moves' if P=='acme' else 'stays'}, Q {'none' if not sec else 'stays' if sec=='stays' else 'moves'}, G declared as one that {G}",base,post,st)
    if sec=='stays':
        d='} namespace legacy { class G; } namespace acme {\n'
        verify('P moves, Q stays, G stays and is declared, P names it in full',base,img(base,P,Q,'friend class legacy::G;',d),['legacy::K','legacy::Seed','legacy::Q','legacy::G'])
