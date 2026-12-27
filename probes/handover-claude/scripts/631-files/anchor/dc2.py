H='''inline int n=0; inline int next(){return ++n;}
template<int I> int vt = next();
'''
L='namespace legacy{ struct E{int v;}; }\n'; P={}
F='int f(){ return vt<2>; }\n'; G='int h(){ return vt<1>; }\n'; M='int main(){ return vt<1>*16+vt<2>; }'
for n,d in {'defarg':'int w(int x=vt<1>);','nsdmi':'struct S{ int h=vt<1>; };','memdefarg':'struct S{ int h(int x=vt<1>); };','none':''}.items():
    P['dc_'+n]=(H,L+d+'\n'+F+G+M,L.replace('legacy','acme')+d+'\n'+G+F+M)
