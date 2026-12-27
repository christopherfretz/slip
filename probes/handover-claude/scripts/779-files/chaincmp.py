import re,sys
def l(f): return {x.split()[0]:x for x in open(f) if x.strip()}
a,b=l(sys.argv[1]),l(sys.argv[2])
g=lambda x:(x.split()[2],int(re.search(r'judged (\d+)',x)[1]),re.search(r'published (\w+)',x)[1],'WRONG' in x,sorted(re.sub(r'.*/s/','',y) for y in re.search(r'moved \[(.*?)\]',x)[1].split(', ')),len(re.findall(r'\[\d+, ',x)),sorted(re.findall(r"'([^' ][^']*)!",x)))
for k in a:
    if k not in b or 'FAILED' in a[k]+b[k]: print(k,a[k][:200],b.get(k,'')[:200]); continue
    x,y=g(a[k]),g(b[k]); print(f"{k:12} {x[0]} {x[1]} -> {y[0]} {y[1]}  stays-searches {x[5]} -> {y[5]}  published {x[2]}/{y[2]} wrong {x[3]}/{y[3]} files same {x[4]==y[4]} stays same {x[6]==y[6]}")
