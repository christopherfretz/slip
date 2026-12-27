"""g++ goes on: requirement 1 holds for g++ and not for clang and the front end; a later one has a lookup that moves the value"""
H='''inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : %s);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
template <class T> struct Id { using t = T; };
namespace acme { int hit(const K<int> &); }
template <class T> concept Al = requires { alignof(typename Id<int(T)>::t); };
template <class T> concept Nw = requires { new int[sizeof(T) - 5]; };
template <class T> concept C = requires (T t) { %s };
'''
F={'alignof-fn':'alignof(typename Id<int(T)>::t); hit(t);','alignof-fn-compound':'{ alignof(typename Id<int(T)>::t) }; { hit(t) };','alignof-fn-type':'alignof(typename Id<int(T)>::t); typename Id<decltype(hit(t))>::t;','new-negative':'new int[sizeof(T) - 5]; hit(t);','nested-alignof':'requires Al<T>; hit(t);','nested-new':'requires Nw<T>; hit(t);'}
P={}
for k,f in F.items():
    for tw,v in(('wrong','50'),('right','7')):
        P[k+'-'+tw]=(H%(v,f),'\nnamespace legacy { struct E { int v; }; }\nbool q = C<legacy::E>;\nint *b = &St<long>::v;\nint *a = &St<int>::v;\nint main() { return n; }\n')

_r=lambda f:open('$BUILD/hdr-scratch/gon/kg-'+f).read(); _x=lambda t:t.replace('#include "dep.h"\n','')
P['kiln-goes-on-wrong']=(_r('dep.h'),_x(_r('legacy.cpp')),_x(_r('moved.cpp')))
P['kiln-goes-on-right']=(_r('dep.h').replace('return 1; }','return 1; }',1),_x(_r('legacy.cpp')).replace('? 50 : 7','? 7 : 7'),_x(_r('moved.cpp')).replace('? 50 : 7','? 7 : 7'))
