src=open('$BUILD/755-scratch/rev.py').read()
a,b=src.split("# price: holder stays",1); b="exec(a+"+b.split("exec(a+",1)[1]
pre=a.replace("P={}\nO=","P={}\nO=",1)
i=pre.index("P['rev-int']"); pre=pre[:i]
new='''
P['price-udir']=(O,prog(1,mv(hT+V)+'using namespace legacy;\\n'+kept(K),'V v; return K<int>{}.f(3) + v.v;'))
P['price-udir-in']=(O,prog(1,mv(hT+V)+kept('using namespace legacy;\\n'+K),'legacy::V v; return legacy::K<int>{}.f(3) + v.v;'))
P['price-using']=(O,prog(1,'namespace legacy { namespace d { '+hT+' }\\n'+V+' }\\n'+kept('using d::helper;\\n'+K),'legacy::V v; return legacy::K<int>{}.f(3) + v.v;'))
P['price-gusing']=(O,prog(1,mv(hT+V)+'using legacy::helper;\\n'+kept(K),'legacy::V v; return legacy::K<int>{}.f(3) + v.v;'))
P['price-two']=(O,prog(1,mv(hT+V+'\\nstruct M { int m = 2; };')+kept(K),'legacy::V v; legacy::M m; return legacy::K<int>{}.f(3) + v.v + m.m;'))
'''
exec(pre+new+b.replace('w/rev/','w/rev2/'))
