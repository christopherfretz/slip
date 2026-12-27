import os,json,subprocess,shutil
B='$BUILD/622-scratch/r4/slip-sw'; M='$BUILD/target/622main/debug/slip'; S='$BUILD/622-scratch/p-r4-main/'; O='$BUILD/622-scratch/r4/ver'; os.makedirs(O,exist_ok=True)
for c in('const-dest','const-global','body-dest','body-global','ro-use-dest','ro-use-global'):
  for std in('17','20','23'):
    w=f'{S}{c}-{std}-judged'; src=w+'/src'; row=[]
    for n,b in(('branch',B),('main',M)):
        st=f'{O}/st-{n}-{c}-{std}'
        q=subprocess.run([b,'parse','--db',w+'/compile_commands.json','--store',st,'--owned',src,'--readonly',src+'/dep','-j','1'],capture_output=True,text=True)
        pl=next((l[5:] for l in q.stdout.splitlines() if l.startswith('plan ')),'?')
        r=f'{O}/{n}-{c}-{std}.json'
        subprocess.run([b,'verify','--plan',pl,'--store',st,'--declared',w+'/d.decl','--root',src,'--post',w+'/img/src','-j','1','--findings','20','--report',r],capture_output=True,text=True)
        R=json.load(open(r)); fs=set()
        def walk(o):
            if isinstance(o,dict):
                if isinstance(o.get('kind'),str) and 'name' in o: fs.add(o['kind']+' '+str(o['name']))
                for v in o.values(): walk(v)
            elif isinstance(o,list):
                for v in o: walk(v)
        walk(R); row.append((n,R['verdict'],sorted(fs))); shutil.rmtree(st)
    v=json.load(open(w+'/v.json')) if 0 else ''
    print(c,std,row)
