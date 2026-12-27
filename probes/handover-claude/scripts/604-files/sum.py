import json,sys
R=[]; seen=set()
for f in sys.argv[1:]:
    for r in json.load(open(f)):
        k=r['p'].split(':')
        if r['p']=='progs5:collide': continue
        R.append(r)
print(len(R),'programs')
for m in ('eng','eng1','engc','engC'):
    b=[r for r in R if r[m]['mv']<r['ord']['mv']]; e=[r for r in R if r[m]['mv']==r['ord']['mv']]; a=[r for r in R if r[m]['mv']>r['ord']['mv']]
    bad=[r['p'] for r in R if r[m]['post'] not in('-',r['pre'])]; sp=[r['p'] for r in R if r[m]['split']]
    print(f'{m}: below {len(b)} equal {len(e)} above {len(a)} wrong {bad} split {sp} judg {sum(r[m]["jud"] for r in R)} max {max(r[m]["jud"] for r in R)}  movers {sum(r[m]["mv"] for r in R)} (ord {sum(r["ord"]["mv"] for r in R)})')
    if m in('engc','engC','eng1'): print('   below:',' '.join(f"{r['p']}:{r[m]['mv']}<{r['ord']['mv']}[{r[m]['stop']}]" for r in b)); print('   above:',' '.join(f"{r['p']}:{r[m]['mv']}>{r['ord']['mv']}" for r in a))
print('ord bad',[r['p'] for r in R if r['ord']['post'] not in('-',r['pre'])],'ord split',[r['p'] for r in R if r['ord']['split']])
print('changed by judged pins (eng1->engc):')
for r in R:
    if r['eng1']!=r['engc']: print('  ',r['p'],'ord',r['ord']['mv'],'eng',r['eng']['mv'],'eng1',r['eng1']['mv'],'->',r['engc']['mv'],r['engc']['stop'],r['engc']['post'],'jud',r['eng1']['jud'],'->',r['engc']['jud'])
print('part 1 lost (eng1<eng):',[(r['p'],r['eng']['mv'],r['eng1']['mv'],r['engc']['mv']) for r in R if r['eng1']['mv']<r['eng']['mv']])
