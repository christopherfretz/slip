import subprocess,re,os,sys
D='$BUILD/727-scratch/f1/rec/'
H='extern "C" int printf(const char*, ...);\n#define P(x) printf("%d ", (int)(x))\n'
S='namespace std { struct source_location {}; }\n'
C={
'block':'namespace a { int pick(int,int b=11){return b;}\nvoid t(){ int pick(int,int=12); P(pick(0)); }\nvoid u(){ P(pick(0)); } }\nint main(){a::t();a::u();P(a::pick(0));}',
'two-blocks':'namespace a { int pick(int,int b=11){return b;}\nvoid t(){ { int pick(int,int=12); P(pick(0)); } { int pick(int,int=13); P(pick(0)); } P(pick(0)); } }\nint main(){a::t();}',
'nested-blocks':'namespace a { int pick(int,int b=11){return b;}\nvoid t(){ int pick(int,int=12); P(pick(0)); { int pick(int,int=13); P(pick(0)); P(a::pick(0)); } P(pick(0)); } }\nint main(){a::t();}',
'block-twice':'namespace a { int pick(int x,int b=11){return x*100+b;}\nvoid t(){ int pick(int,int=12); int pick(int=1,int); P(pick()); } }\nint main(){a::t();}',
'block-lambda':'namespace a { int pick(int,int b=11){return b;}\nvoid t(){ int pick(int,int=12); auto l=[]{ return pick(0); }; P(l()); struct L { static int m(){ return pick(0); } }; P(L::m()); } }\nint main(){a::t();}',
'block-before':'namespace a { void t(){ int pick(int,int=12); P(pick(0)); }\nint pick(int,int b=11){return b;}\nvoid u(){ P(pick(0)); } }\nint main(){a::t();a::u();}',
'block-only':'namespace a { int pick(int,int); void t(){ int pick(int,int=12); P(pick(0)); }\nint pick(int,int b){return b;} }\nint main(){a::t();}',
'block-template':'namespace a { int pick(int,int b=11){return b;}\ntemplate<class T> int t(T){ int pick(int,int=12); return pick(0); }\ntemplate<class T> int d(T){ int pick(int,T=T(13)); return pick(T(0)); } }\nint main(){P(a::t(1));P(a::d(1));}',
'later-redecl':'namespace a { int pick(int,int); int pick(int,int=11); int pick(int=1,int); void t(){ P(pick()); }\nint pick(int x,int b){return x*100+b;} }\nint main(){a::t();P(a::pick(0));}',
'reopened':'namespace a { int pick(int,int); } namespace a { int pick(int,int=11); } namespace a { int pick(int,int); void t(){ P(pick(0)); } int pick(int,int b){return b;} }\nint main(){a::t();}',
'c-linkage':'namespace a { extern "C" int pick(int,int=11); void t(){P(pick(0));} } namespace b { extern "C" int pick(int,int=12); void t(){P(pick(0));} }\nextern "C" int pick(int,int b){return b;}\nint main(){a::t();b::t();P(a::pick(0));P(b::pick(0));}',
'c-linkage-block':'extern "C" int pick(int,int b=11){return b;}\nvoid t(){ extern int pick(int,int=12); P(pick(0)); }\nint main(){t();P(pick(0));}',
'using-block':'namespace a { int pick(int,int); }\nvoid t(){ using a::pick; P(pick(0,9)); }\nnamespace a { int pick(int,int=11); }\nvoid u(){ using a::pick; P(pick(0)); { int pick(int,int=12); } }\nnamespace a { int pick(int,int b){return b;} }\nint main(){t();u();}',
'using-late':'namespace a { int pick(int,int); }\nusing a::pick;\nnamespace a { int pick(int,int=11); }\nvoid t(){ P(pick(0)); }\nnamespace a { int pick(int,int b){return b;} }\nint main(){t();}',
'using-class':'struct B { int pick(int,int b=11){return b;} static int s(int,int b=12){return b;} };\nstruct D : B { using B::pick; using B::s; int pick(char*,int b=13){return b;} int t(){ return pick(0*1+1); } };\nint main(){ D d; P(d.pick(1)); P(d.t()); P(D::s(0)); char c; P(d.pick(&c)); }',
'friend-def':'namespace a { struct S { friend int pick(S,int b=11){return b;} }; void t(){ P(pick(S())); } }\nint main(){a::t();P(pick(a::S()));}',
'friend-redecl':'namespace a { int pick(int,int b=11); struct S { friend int pick(int,int); int m(){return pick(0);} }; int pick(int,int b){return b;} void t(){P(pick(0));} }\nint main(){a::t();P(a::S().m());}',
'member-out':'struct M { int g(int,int); int h(int,int=12); static int s(int,int); };\nint M::g(int,int b=11){return b;}\nint M::h(int=1,int b){return b;}\nint M::s(int,int b=13){return b;}\nint main(){M m;P(m.g(0));P(m.h());P(M::s(0));}',
'fn-template':'template<class T> int pick(T,int b=11){return b;}\ntemplate<> int pick<char>(char,int b){return 100+b;}\ntemplate<class T> int dep(T,T b=T(12)){return b;}\ntemplate<> int dep<long>(long,long b){return 100+b;}\ntemplate<class T> int use(T t){return pick(t)+0*dep(t);}\nint main(){P(pick(0));P(pick(\'a\'));P(dep(0));P(dep(0L));P(use(0));}',
'fn-template-redecl':'template<class T> int pick(T,int); template<class T> int pick(T,int=11);\nint main(){P(pick(0));}\ntemplate<class T> int pick(T,int b){return b;}',
'class-template':'template<class T> struct M { int g(T,int b=11){return b;} static int s(T,T b=T(12)){return b;} template<class U> int u(U,int b=13){return b;} int o(int,int=14); M(T,T=T(15)):v(16){} int v; };\ntemplate<class T> int M<T>::o(int,int b){return b;}\nint main(){M<int> m(0);P(m.g(0));P(M<int>::s(0));P(m.u(0));P(m.o(0));}',
'ctor':'struct A { int v; A(int,int b=11):v(b){} explicit A(char*,int b=12); };\nA::A(char*,int b):v(b){}\nstruct D : A { using A::A; }; struct E : A { E():A(0){} };\nint take(A a){return a.v;}\nint main(){P(A(0).v);A x=0;P(x.v);P(D(0).v);P(E().v);char c;P(D(&c).v);P(take(3));P((new A(0))->v);}',
'default-of-default':'namespace a { int one(int,int b=11){return b;}\nint pick(int,int b=one(0)){return b;}\nvoid t(){ int one(int,int=12); int pick(int,int=one(0)); P(pick(0)); P(one(0)); P(a::pick(0)); } }\nint main(){a::t();}',
'lambda':'int main(){ auto l=[](int,int b=11){return b;}; P(l(0)); auto g=[](auto,int b=12){return b;}; P(g(0)); auto n=[](int,int b=[](int q=13){return q;}()){return b;}; P(n(0)); }',
'operator':'struct O { int operator()(int,int b=11)const{return b;} }; int main(){ O o; P(o(0)); P(O()(0)); }',
'local-class':'int main(){ struct L { int m(int,int b=11){return b;} }; P(L().m(0)); }\ntemplate<class T> int lt(){ struct L { int m(int,int b=T(12)){return b;} }; return L().m(0); }\nint z(){return lt<int>();}',
'new-delete':'typedef decltype(sizeof 0) sz; struct T { int v; static int k; void*operator new(sz n,int b=11); void operator delete(void*){} void operator delete(void*,int){} }; int T::k; char buf[64]; void*T::operator new(sz,int b){k=b;return buf;}\nint main(){ new T; P(T::k); }',
'macro':'#define DEF =11\n#define CALL(f) f(0)\nnamespace a { int pick(int,int b DEF){return b;} void t(){ int pick(int,int=12); P(CALL(pick)); P(CALL(a::pick)); } }\nint main(){a::t();}',
'alias-ns':'namespace a { int pick(int,int b=11){return b;} } namespace n=a; using namespace a;\nint main(){P(n::pick(0));P(pick(0));int pick(int,int=12);}',
'two-functions':'namespace a { int pick(int,int b=11){return b;}\nvoid t(){ int pick(int,int=12); P(pick(0)); }\nvoid u(){ int pick(int,int=13); P(pick(0)); } void v(){P(pick(0));} }\nint main(){a::t();a::u();a::v();}',
'nested-plain':'namespace a { int pick(int,int b=11){return b;}\nvoid t(){ int pick(int,int=12); P(pick(0)); { int pick(int,int); P(pick(0,7)); } P(pick(0)); } }\nint main(){a::t();}',
'sibling-plain':'namespace a { int pick(int,int b=11){return b;}\nvoid t(){ { int pick(int,int=12); P(pick(0)); } { int pick(int,int); P(pick(0,7)); } } }\nint main(){a::t();}',
'sibling-invalid':'namespace a { int pick(int,int b=11){return b;}\nvoid t(){ { int pick(int,int=12); P(pick(0)); } { int pick(int,int); P(pick(0)); } } }\nint main(){a::t();}',
'sibling-overload':'namespace a { int pick(int,int b){return b;} int pick(long){return 50;}\nvoid t(){ { int pick(int,int=12); P(pick(0)); } { int pick(int,int); int pick(long); P(pick(0)); } } }\nint main(){a::t();}',
'nested-overload':'namespace a { int pick(int,int b){return b;} int pick(long){return 50;}\nvoid t(){ int pick(int,int=12); P(pick(0)); { int pick(int,int); int pick(long); P(pick(0)); } } }\nint main(){a::t();}',
'functions-overload':'namespace a { int pick(int,int b){return b;} int pick(long){return 50;}\nvoid t(){ int pick(int,int=12); P(pick(0)); } void u(){ int pick(int,int); int pick(long); P(pick(0)); } }\nint main(){a::t();a::u();}',
'ns-block-overload':'namespace a { int pick(int,int b=11){return b;} int pick(long){return 50;}\nvoid t(){ int pick(int,int); int pick(long); P(pick(0)); } }\nint main(){a::t();}',
'c-overload':'namespace a { extern "C" int pick(int,int=11); } namespace b { extern "C" int pick(int,int); int pick(long){return 50;} void t(){P(pick(0));} }\nextern "C" int pick(int,int b){return b;}\nint main(){b::t();}',
'c-same-block':'namespace a { extern "C" int pick(int,int=11); } namespace b { extern "C" int pick(int,int=12); void t(){ int pick(int,int=13); P(pick(0)); } }\nextern "C" int pick(int,int b){return b;}\nint main(){b::t();P(b::pick(0));P(a::pick(0));}',
'friend-overload':'namespace a { int pick(int,int); struct S { int k; }; int pick(int,int b=11){return b;} int pick(long){return 50;} struct Q { friend int pick(int,int); int m(){return pick(0);} }; }\nint main(){P(a::Q().m());}',
'inline-ns':'namespace a { inline namespace v { int pick(int,int); } int v::pick(int,int b=11){return b;} void t(){P(pick(0));} }\nint main(){a::t();P(a::v::pick(0));}',
}
if __name__=='__main__':
    ex='$BUILD/target/727/debug/examples/defaults727'; bad=0
    for n in sys.argv[1:] or C:
        t=H+C[n]+'\n'; f=D+n+'.cpp'; open(f,'w').write(t); lines=t.split('\n'); vals={}
        for std in ('17','20','23'):
            for c in ('clang++-19','g++-13'):
                q=subprocess.run([c,'-w','-std=c++'+std,f,'-o',D+n+'.x'],capture_output=True,text=True)
                vals[std,c]=subprocess.run([D+n+'.x'],capture_output=True,text=True).stdout.split() if q.returncode==0 else 'ERR '+[l for l in q.stderr.split('\n') if 'error' in l][0][-120:]
        out=subprocess.run([ex,f],capture_output=True,text=True).stdout
        for part in out.split('== ')[1:]:
            std=part.split('\n')[0][-2:]; rec=[]
            for l in part.split('\n'):
                m=re.search(r'of (\S+)#(\d+) block (\w+) inst (\w+) pending (\w+) default (\w+) at (.*?) same-as-unit (\w+)',l)
                if m:
                    k=re.findall(r'(?:line|col\w*)\D*(\d+)',m[7]) or re.findall(r'\d+',m[7]); txt=lines[int(k[0])-1][int(k[1])-1:][:14] if len(k)>=2 else '?'
                    rec.append(re.split(r'[,){;]',txt)[0]+('/block' if m[3]=='true' else '')+('/inst' if m[4]=='true' else '')+('' if m[8]=='true' else '/NOT-UNIT'))
            err=[l for l in part.split('\n') if 'error:' in l or (l.startswith('errors') and not l.startswith('errors 0'))]
            print(n,std,'clang',' '.join(vals[std,'clang++-19']) if isinstance(vals[std,'clang++-19'],list) else vals[std,'clang++-19'],'| gcc',' '.join(vals[std,'g++-13']) if isinstance(vals[std,'g++-13'],list) else vals[std,'g++-13'],'| record',' ; '.join(rec),err[:2] or '',flush=True)
