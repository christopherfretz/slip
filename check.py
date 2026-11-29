import sys,subprocess,os,tempfile,shutil
for p in sys.argv[1:]:
    src=open(p).read()
    parts=src.split('//@file ')
    d=tempfile.mkdtemp(dir='/Volumes/AgentWork/slip-helper/.build/review-122/c')
    main=parts[0]
    for x in parts[1:]:
        name,_,body=x.partition('\n'); open(os.path.join(d,name.strip()),'w').write(body)
    res=[]
    for b in [False,True]:
        open(os.path.join(d,'main.cpp'),'w').write(('#define B 1\n' if b else '\n')+main)
        r=subprocess.run(['clang++-19','-std=c++20','-fsyntax-only','-I',d,os.path.join(d,'main.cpp')],capture_output=True,text=True)
        res.append('ok' if r.returncode==0 else 'ERR '+(r.stderr.splitlines()[0] if r.stderr else ''))
    print(os.path.basename(p), res)
    shutil.rmtree(d)
