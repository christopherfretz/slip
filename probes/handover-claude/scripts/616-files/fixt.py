"""every .cpp of the digest and verify fixture directories as one database (std and flags from its comment lines)"""
import json,pathlib,re,sys
out=[];R=pathlib.Path('$BUILD/wt/616/crates'); 
for d in ('slip_digest/tests','slip_verify/tests','slip_cli/tests'):
    for p in sorted((R/d).rglob('*.c*')):
        if p.suffix not in('.cpp','.cc','.cxx','.c'): continue
        t=p.read_text(errors='replace'); s=re.search(r'^// std: *(\S+)',t,re.M); f=re.search(r'^// (?:flags|args): *(.*)$',t,re.M)
        std=sys.argv[1] if sys.argv[1]!='own' else (s[1] if s else 'c++17')
        c=['/usr/bin/clang'] if p.suffix=='.c' else ['/usr/bin/clang++-19','-std='+std]
        out.append({'directory':str(p.parent),'file':p.name,'arguments':c+['-I.']+(f[1].split() if f else [])+['-c',p.name]})
json.dump(out,open(sys.argv[2],'w')); print(len(out))
