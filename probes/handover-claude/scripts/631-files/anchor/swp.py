H='''inline int n=0; inline int next(){return ++n;}
template<int I> struct N { static inline int m = next(); };
template<int I> inline int* vt = &N<I>::m;
'''
L='namespace legacy{ struct E{int v;}; }\n'; P={}
A=L.replace('legacy','acme'); M='int main(){ return N<1>::m*16+N<2>::m; }'
f='inline int f(){ return N<2>::m; }\n'; k='inline int k(){ return 0; }\n'
for t,(d,h) in dict(N=('int w(int x=N<1>::m);\n','inline int h(){ return N<1>::m; }\n'),S=('struct S{ int x=N<1>::m; };\n','inline int h(){ return N<1>::m; }\n'),C=('int w(int* x=vt<1>);\n','inline int h(){ return *vt<1>; }\n')).items():
    P[f'sw_{t}_wrong']=(H,L+d+f+h+M,A+h+f+d+M)
    P[f'sw_{t}_right']=(H,L+d+k+h+M,A+h+k+d+M)
    P[f'sw_{t}_after']=(H,L+h+d+f+M,A+h+f+d+M)
