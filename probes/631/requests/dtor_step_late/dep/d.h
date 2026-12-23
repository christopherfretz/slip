extern "C" [[noreturn]] void _Exit(int);
inline int s=0; struct R{ int v; constexpr R(int i):v(i){} ~R(){ s=s*4+v; } };
struct Z{ ~Z(){ _Exit(s); } }; __attribute__((init_priority(101))) Z z0;
template<class T> struct X{ static R m; }; template<class T> R X<T>::m(sizeof(T)==4?1:3);
template<class T> auto af(){ return &X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
template<class T> char f(T,int=sizeof(af<T>()));
namespace legacy{ } namespace acme{ template<class T> decltype(f(T())) hit(const B&,T); }
template<class T> constexpr int cf(){ return sizeof(f(T())); }
