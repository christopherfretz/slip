# Prints the PR table of the 42 turned programs from turned-table.out (C++23, closed world).
import re
R={}
for l in open('turned-table.out'):
    x=[y.strip() for y in l.split(' | ')]; std,w,when=x[1].split(); R[(x[0],std,w,when)]=x[2:]
def test(n):
    if n.startswith('wp584-lookup-'):
        r=n[13:]; return {'read-only':'kept_call','later':'kept_call','type-moves':'new_declaration','earlier':'new_declaration'}.get(r,'lookup_changes')
    for a,b in (('wp584-directive','directive'),('wp584-split','split'),('wp584-stringized','stringized'),('wp584-overload','moved_type'),('wp584-swap','swap'),('wp584-blind','blinded_site'),('wp584-changed','blinded_site'),('wp610','another_overload'),('wp636-around','around_the_place'),('wp636-difference-last','stays_last'),('wp636-difference','difference_stays_before'),('wp636-two','one_after_the_other'),('wp636-twin','macro_names')):
        if n.startswith(a): return b
def fmt(r):
    t=re.sub(r"[\[\]'\"]","",r[1]).replace('legacy::','')
    t=re.sub(r'FILE\(((?:[^()]|\([^()]*\))*)\):',lambda m:'whole file ('+m[1].replace('file: ','')+'):',t)
    return t or 'nothing'
g={'A':[],'B':[],'C':[]}
for n in sorted({k[0] for k in R}):
    b,a=R[(n,'c++23','closed','before')],R[(n,'c++23','closed','now')]
    if b[:2]==a[:2]: continue
    pb,pa='PUB' in b[0],'PUB' in a[0]
    mv=lambda r:re.search(r'm(\d+)',r[0])[1]
    std=[s[3:] for s in ('c++17','c++20','c++23') if 'ERR/ERR/ERR' not in R[(n,s,'closed','now')][2]]
    g['A' if pa and not pb else 'B' if pa else 'C'].append(f"| {test(n)} | {n[6:]} | {fmt(b)} | {fmt(a)} | {mv(b)} -> {mv(a)} | {a[2] if pa else b[2].split(' ->')[0]} | {', '.join(std)} |")
for k,t in (('A','Nothing was published before, the right image now'),('B','Published before and now'),('C','Nothing published before or now; the reason or the unit differs')):
    print(f"\n### {t}: {len(g[k])}\n\n| test | program | stayed before | stays now | movers | values (clang 19 / g++ 13 / g++ 14) | C++ |\n|---|---|---|---|---|---|---|"); print('\n'.join(g[k]))
