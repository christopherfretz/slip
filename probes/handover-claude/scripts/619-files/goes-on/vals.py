import sys,re,subprocess,tempfile,os,importlib
G='--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13'; sys.path.insert(0,'$BUILD/hdr-scratch/gon')
for m in sys.argv[1:]:
    for k,q in importlib.import_module(m).P.items():
        o={}
        for s in('c++20','c++23'):
            for c,a in {'g13':['g++-13'],'g14':['g++-14'],'g16':['$BUILD/gcc16/g++-16'],'c19':['clang++-19',G],'c22':['clang++-22',G]}.items():
                v=[]
                for t in(q[1],q[2] if len(q)>2 else re.sub(r'\blegacy\b','acme',q[1])):
                    d=tempfile.mkdtemp(); open(d+'/m.cpp','w').write(q[0]+t); p=subprocess.run([*a,'-std='+s,'-w',d+'/m.cpp','-o',d+'/x'],capture_output=True,text=True); v.append(('NB',p.stderr[:200]) if p.returncode else subprocess.run([d+'/x']).returncode); subprocess.run(['rm','-f',d+'/m.cpp',d+'/x'])
                o[s[-2:]+c]=v
        print(k,o)
