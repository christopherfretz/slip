"""after a failed callee g++ goes on into the arguments and completes W<T>, whose member asks for hit"""
H='''inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : %s);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
namespace acme { int hit(const K<int> &); }
int hit(...);
template <class T> T &&dv();
template <class T> struct W { char c[sizeof(hit(dv<T>()))]; };
template <class T, class U> concept C = requires (T t, U u) { static_cast<T &&>(t).foo(%s); };
'''
F={'class':('static_cast<U &&>(u)','W<legacy::E>'),'ref':('static_cast<U &&>(u)','W<legacy::E> &'),'memptr':('static_cast<U &&>(u)','int W<legacy::E>::*'),'sizeof':('sizeof(u)','W<legacy::E>'),'sizeof-ref':('sizeof(u)','W<legacy::E> &')}
P={}
for k,(a,u) in F.items():
    for tw,v in(('wrong','50'),('right','7')):
        P['callee-'+k+'-'+tw]=(H%(v,a),'\nnamespace legacy { struct E { int v; }; }\nbool q = C<legacy::E, %s>;\nint *b = &St<long>::v;\nint *a = &St<int>::v;\nint main() { return n; }\n'%u)
