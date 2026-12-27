import subprocess,os,json,shutil,sys
S='$BUILD/590-scratch/'; OLD,NEW=S+'slip-f1a170d4da',S+'slip-gap3'
def run(exe,d,mode):
    r=d+'/src'
    a={'engine':['--judged-control','--judge-rounds','40'],'ordinary':[]}[mode]
    for f in('p','q'):
        if os.path.exists(d+'/'+f): os.remove(d+'/'+f)
    o=subprocess.run([exe,'migrate','run','--closed-world','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',r+'/own','--readonly',r+'/dep','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',r]+a,cwd=d,capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'))
    p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
    t=o.stdout+o.stderr
    return o.returncode,sorted(l.split()[1].split('/')[-1] for l in p.splitlines() if l.startswith('+++ ')),[l[-170:] for l in t.splitlines() if l.startswith(('stays','slip:','judged control','migrate run'))]
for prog in ('f2_body_form_b','f1_body_form_a','b0_form_b'):
  for mode in('engine','ordinary'):
    for name,seq in(('old alone',[OLD]),('new alone',[NEW]),('old then new',[OLD,NEW]),('new then old',[NEW,OLD])):
        d=os.getcwd()+f'/x-{prog}-{mode}-{name.replace(" ","_")}'
        if os.path.exists(d): shutil.rmtree(d)
        os.makedirs(d); shutil.copytree(f'w-g3/{prog}-17-engine/src',d+'/src')
        j=json.load(open(f'w-g3/{prog}-17-engine/cdb.json'))
        for e in j: e['directory']=d+'/src'
        json.dump(j,open(d+'/cdb.json','w'))
        for x in seq: res=run(x,d,mode)
        print(prog,mode,name,res[0],res[1]); [print('      ',l) for l in res[2]]
