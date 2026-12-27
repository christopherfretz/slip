import sys; sys.argv=['x']; from anc import run; import pathlib
H='extern "C" int printf(const char*,...); extern "C" int puts(const char*);\nstruct D{ const char* n; constexpr D(const char*s):n(s){} ~D(){ printf("%s ",n);} };\ntemplate<int I> struct R{ static D d; }; template<int I> D R<I>::d("inst");\n'
r='inline D& w(){ return R<1>::d; }\n'
for n,v in {'literal_dtor':'D a("a");\n','constinit_dtor':'constinit D a("a");\n','fnarr':'D a[2]={"a0","a1"};\n'}.items():
    o=[]
    for s,src in (('pre',r+v),('post',v+r)):
        d=pathlib.Path('g')/f'dt_{n}-{s}'; d.mkdir(parents=True,exist_ok=True); (d/'m.cpp').write_text(H+src+'int main(){}\n'); o.append(run(d))
    for k in o[0]: print(n,k,o[0][k][:50],'->',o[1][k][:50],'*' if o[0][k]!=o[1][k] else '')
