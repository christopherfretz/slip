import json,sys,os,subprocess
W='$BUILD/702-scratch/dr/ref'; os.makedirs(W,exist_ok=True)
T='/tmp/slip-cli-wp272-wp609-'
for t,names in (('added-1187597-25','argument_variable_23 member_variable_23'),('other-callee-1187597-3','lambda_never_run_23'),('local-bodies-1187597-2',' '.join(f'type_{x}_23' for x in 'alias alias_local field nttp_call nttp_class ret static_field targ_alias targ_class targ_type var var_local'.split())),('library-1187597-38','std_swap eq_base lt_conv hash_template class_moves')):
    d=T+t+'/engine-0'; s=json.load(open(d+'/summary.json')); st=s['rounds'][0]['site_ladders']['judged_control']['stays'][0]
    for n in names.split():
        r=[r for r in st['unpublished']['readers'] if r['main'].endswith('/'+n+'.cpp')][0]
        c=[(w['evidence']['post']['path'],w['evidence']['post']['content']) for w in r['rows'] if isinstance(w.get('evidence'),dict) and (w['evidence'].get('post') or {}).get('content')]
        own=[h for p,h in c if p.endswith('/'+n+'.cpp')]
        text=open(d+'/store/blobs/'+own[0]).read() if own else None
        orig=open(d+f'/src/{n}.cpp').read(); allm=orig.replace('namespace llvm::sys {','namespace llvm::msys {')
        out=[]
        if text:
            open(f'{W}/{n}.cpp','w').write(text)
            for cc in('clang++-19','g++-13','g++-14'):
                p=subprocess.run([cc,'-std=c++23','-w',f'{W}/{n}.cpp','-o',f'{W}/x'],capture_output=True,text=True)
                out.append(subprocess.run([W+'/x']).returncode if p.returncode==0 else 'no: '+p.stderr[:200])
        print(n,'own text' if own else 'NO OWN TEXT',set(os.path.basename(p) for p,_ in c),'all-move' if text==allm else 'other text',out)
