H='''inline int n=0; inline int next(){return ++n;}
template<int I> struct N { static inline int m = next(); };
template<int I> int vt = next();
'''
L='namespace legacy{ struct E{int v;}; }\n'; A='int a=next();\n'; P={}
def mv(k,decl,main): P[k]=(H,L+decl+A+main,L.replace('legacy','acme')+A+decl+main)
U='int main(){ return a*16+%s; }'; O='int main(){ return a*16; }'
for t,e in(('N','N<1>::m'),('V','vt<1>')):
    mv('da_defarg_'+t,'int w(int x=%s);\n'%e,U%e)
    mv('da_defarg_only_'+t,'int w(int x=%s);\n'%e,O)
    mv('da_nsdmi_'+t,'struct S{ int h=%s; };\n'%e,U%e)
    mv('da_nsdmi_only_'+t,'struct S{ int h=%s; };\n'%e,O)
    mv('da_body_'+t,'inline int w(){ return %s; }\n'%e,U%e)
    mv('da_body_only_'+t,'inline int w(){ return %s; }\n'%e,O)
    mv('da_sizeof_'+t,'using W=char[sizeof(%s)];\n'%e,U%e)
