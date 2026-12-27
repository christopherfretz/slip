import re,sys,subprocess
T=sys.argv[1]+'/'
for p in subprocess.run(['git','-C',T,'grep','-l','cmdline_skipped:','--','*.rs'],capture_output=True,text=True).stdout.split():
    s=open(T+p).read(); L=s.split('\n'); out=[]; n=0
    for i,l in enumerate(L):
        out.append(l)
        m=re.match(r'( *)(?:cmdline_skipped): .*,$',l)
        if m and p!='crates/slip_model/src/shard.rs':
            # the literal: lines around with the same indent, up to its closing brace
            ind=m[1]; a=i
            while not (L[a].startswith(ind[:-4]) and not L[a].startswith(ind)): a-=1
            b=i
            while L[b].startswith(ind) or not L[b].strip(): b+=1
            blk='\n'.join(L[a:b])
            if 'Shard' in L[a] and not re.search(r'\bc_homes\b',blk) and not re.search(r'^ *\.\.',blk,re.M):
                out.append(ind+'c_homes: None,'); n+=1
    if n: print(p,n); open(T+p,'w').write('\n'.join(out))
