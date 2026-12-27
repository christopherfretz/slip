import subprocess,itertools
F={'alignof-fn':'alignof(typename Id<int(T)>::t);','sizeof-fn':'sizeof(typename Id<int(T)>::t);','alignof-voidfn':'alignof(typename Id<void()>::t) + sizeof(T);','sizeof-void':'sizeof(typename Vo<T>::t);','alignof-void':'alignof(typename Vo<T>::t);','voidptr-plus':'(typename Vo<T>::t *)nullptr + 1;','fnptr-plus':'(typename Id<int(T)>::t *)nullptr + 1;','zero-array':'typename Id<int[sizeof(T) - 4]>::t;','new-zero':'new int[sizeof(T) - 5];','alignof-expr':'alignof(t);','fnptr-voidp':'static_cast<void *>((int (*)(T))nullptr);','reint':'(void *)(int (*)(T))nullptr == (int (*)(T))nullptr;','ptr-lt':'(T *)nullptr < 0;','ptr-int-eq':'(T *)nullptr == 1;','dyn':'dynamic_cast<int *>(&t);','goto-label':'t.v++ + t.v++;','rv-addr':'&T{1};','addr-temp':'&static_cast<T &&>(t);','neg-ptr':'-(T *)nullptr;','narrow':'int{t.v + 0L};','narrow2':'char{t.v};','shift':'typename In2<(1 << (sizeof(T) + 40))>::t;','ovf':'typename In2<(2147483647 + (int)sizeof(T))>::t;','abs':'new typename Abs<T>::t;','incomplete':'sizeof(typename Id<T[]>::t);','del-inc':'delete (typename Inc<T> *)nullptr;','cond-void':'t.v ? (void)0 : t.v;','cond-throw':'t.v ? throw 1 : t.v;','static-call':'T::v;','enumcmp':'(typename E1<T>::t)0 == (typename E2<T>::t)0;','ptr-diff':'(typename Vo<T>::t *)0 - (typename Vo<T>::t *)0;','bitfield-ref':'typename Bf<T>::t{}.b;','refbf':'fr(typename Bf<T>::t{}.b);','lref-tmp':'frr(1 + t.v);','offsetof':'__builtin_offsetof(T, v);','typeid':'(T const volatile *)&t;','cast-lv':'((long &)t.v)++;','cast-assign':'(long)t.v = 1;','comma-lv':'(t.v, t.v) = 1;','inc-bool':'(typename Id<bool>::t &)t.v)++;','bool-inc':'bi<T>()++;','reg':'t.v = (T *)nullptr;','ptr-to-int':'(int)(T *)nullptr;','ptr-to-int-rc':'reinterpret_cast<int>((T *)nullptr);','priv':'typename Pv<T>::t;','priv-mem':'Pv<T>{}.m;','ambig':'Am<T>{}.x;','const-new':'new const T;','const-def':'new const typename Nc<T>::t;','ref-ref':'typename Id<T &>::t * ;'}
H='''template <class T> struct Id { using t = T; }; template <class T> struct Vo { using t = void; }; template <int I> struct In2 { using t = int; }; template <class T> struct Abs { struct t { virtual void f() = 0; }; }; template <class T> struct Inc; template <class T> struct E1 { enum t { a }; }; template <class T> struct E2 { enum t { a }; }; template <class T> struct Bf { struct t { int b : 3; }; }; void fr(int &); void frr(int &); template <class T> bool &bi(); template <class T> class Pv { using t = int; int m; }; struct A1 { int x; }; struct A2 { int x; }; template <class T> struct Am : A1, A2 { }; template <class T> struct Nc { struct t { int q; }; };
struct E { int v; };
'''
G='--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13'
CC={'g13':['g++-13'],'g14':['g++-14'],'g16':['$BUILD/gcc16/g++-16'],'c19':['clang++-19',G],'c22':['clang++-22',G]}
for k,f in F.items():
    r={}
    for s in('c++20','c++23'):
        for c,a in CC.items():
            o='x'; 
            for v in('true','false'):
                p=subprocess.run([*a,'-std='+s,'-w','-fsyntax-only','-xc++','-'],input=H+'template <class T> concept C = requires (T t) { %s };\nstatic_assert(C<E> == %s);\n'%(f,v),capture_output=True,text=True)
                if p.returncode==0: o=v[0]
            r[s[-2:]+c]=o
    if len(set(r.values()))>1: print(k,f,r)
