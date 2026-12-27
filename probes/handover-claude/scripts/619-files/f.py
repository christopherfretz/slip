"""deep/f.py: the front end's form and variants: `hit` fails with the same routes, the difference is one level down."""
import subprocess,sys,re
K='$BUILD/target/619t/kilnpp/release/kiln++'
TOP='''inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : @);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
template <class T> T dv();
template <class T> constexpr bool empty() { return __is_empty(T); }
'''
CK='template <class T> concept C = !requires (T t) { hit(t); };\n'
END='''static_assert(C<legacy::E>);
int *b = &St<long>::v;
int *a = &St<int>::v;
int z = sizeof(K<int>);
int main() { return n; }
'''
E='namespace legacy { struct E { int v; }; }\n'
T='namespace acme { int touch(const K<int>&); }\n'
Y='struct Y { };\n'
V={
'given':(T+'struct W { template <class U, int = sizeof(touch(U{}))> W(U); };\nint hit(W);\n'+CK,E),
'given-pre':(T+'struct W { template <class U, int = sizeof(touch(U{}))> W(U); };\nint hit(W);\n'+CK.replace('= !req','= !empty<T>() && !req'),E),
'given-found':(T+'int touch(...);\nstruct W { template <class U, int = sizeof(touch(U{})), class = typename U::nope> W(U); };\nint hit(W);\n'+CK,E),
'convfn':(T+Y+'int hit(Y);\n'+CK,'namespace legacy { struct E { int v; template <class U, int = sizeof(touch(dv<E>())) + sizeof(U)> operator U() const; }; }\n'),
'convfn-nt':(T+Y+'int hit(Y);\ntemplate <class S> struct Src { template <class U, int = sizeof(touch(dv<S>())) + sizeof(U)> operator U() const; };\ntemplate <class T> concept C = !requires (Src<T> t) { hit(t); };\n',E),
'defarg':(T+'template <class U, int = sizeof(touch(U{}))> int hit(U);\n'+CK,E),
'constr':(T+'template <class U> requires (sizeof(touch(U{})) == 4) int hit(U);\n'+CK,E),
'constr-req':(T+'template <class U> requires requires (U u) { touch(u); } int hit(U);\n'+CK,E),
'constr-conc':(T+'template <class U> concept Tc = requires (U u) { touch(u); };\ntemplate <Tc U> int hit(U);\n'+CK,E),
'constr-ctor':(T+'template <class U> concept Tc = requires (U u) { touch(u); };\nstruct W { template <Tc U> W(U); };\nint hit(W);\n'+CK,E),
'explicit':(T+'struct W { template <class U> explicit(sizeof(touch(U{})) == 4) W(U); };\nint hit(W);\n'+CK,E),
'noex':(T+'struct W { template <class U> W(U) noexcept(sizeof(touch(U{})) == 4); W(const W&) = delete; };\nint hit(W&);\n'+CK,E),
'two-level':(T+'struct W { template <class U, int = sizeof(touch(U{}))> W(U); };\nint mid(W);\nstruct W2 { template <class U, int = sizeof(mid(U{}))> W2(U); };\nint hit(W2);\n'+CK,E),
'member':(T+'struct W { template <class U, int = sizeof(touch(U{}))> W(U); };\nstruct Mm { int hit(W); };\ntemplate <class T> concept C = !requires (T t) { Mm().hit(t); };\n',E),
'builtin':(T+'struct W { template <class U, int = sizeof(touch(U{}))> W(U); operator int() const; };\ntemplate <class T> struct Cv { operator K<T>*() const; };\ntemplate <class T> concept C = !requires (T t) { t + 1; };\n','namespace legacy { struct E { int v; template <class U, int = sizeof(touch(dv<E>())) + sizeof(U)> operator U*() const; }; }\n'),
'builtin-sub':(T+'int arr[3];\ntemplate <class T> concept C = !requires (T t) { arr[t]; };\n','namespace legacy { struct E { int v; template <class U, int = sizeof(touch(dv<E>())) + sizeof(U)> operator U() const; }; }\n'),
'builtin-neg':(T+'template <class T> concept C = !requires (T t) { !t; };\n','namespace legacy { struct E { int v; template <class U, int = sizeof(touch(dv<E>())) + sizeof(U)> operator U() const; }; }\n'),
'builtin-cond':(T+'template <class T> concept C = !requires (T t) { t ? 1 : 2; };\n','namespace legacy { struct E { int v; template <class U, int = sizeof(touch(dv<E>())) + sizeof(U)> operator U() const; }; }\n'),
'trait':(T+'struct W { template <class U, int = sizeof(touch(U{}))> W(U); };\ntemplate <class T> concept C = !__is_constructible(W, T) && !requires (T t) { hit(t); };\n',E),
'init':(T+'struct W { template <class U, int = sizeof(touch(U{}))> W(U); };\ntemplate <class T> concept C = !requires (T t) { W{t}; };\n',E),
}
P={}
for n,(d,e) in V.items():
    for w,v in(('wrong','50'),('right','7')): P[f'{n}-{w}']=(TOP.replace('@',v)+d,e+END)
if __name__=='__main__':
    sel=sys.argv[1:] or list(V)
    for n in sel:
        dep,pre=P[n+'-wrong']; out=[]; rec=[]
        for t,s in(('before',pre),('after',pre.replace('legacy','acme'))):
            open(f'{n}.{t}.cpp','w').write(dep+s)
            for cc in('clang++-19','g++-14'):
                r=subprocess.run([cc,'-std=c++20','-w',f'{n}.{t}.cpp','-o','x'],capture_output=True,text=True)
                out.append(subprocess.run(['./x']).returncode if not r.returncode else 'NB '+next(l for l in r.stderr.splitlines() if 'error' in l)[-90:])
            d=subprocess.run([K,'-std=c++20','-fsyntax-only','-fkiln-written-ref-keys','-fkiln-dump-written-refs',f'{n}.{t}.cpp'],capture_output=True,text=True)
            L=[l for l in (d.stdout+d.stderr).splitlines() if 'key=' in l]; open(f'{n}.{t}.records','w').write('\n'.join(L)+'\n')
            rec.append([l for l in L if '(unres' in l or 'delegat' in l or ' via' in l or 'unaccounted=' in l or 'edge' in l])
        print('==',n,out)
        if len(sel)<4:
            for r in rec: print('\n'.join('   '+l[:260] for l in r)); print('   --')
