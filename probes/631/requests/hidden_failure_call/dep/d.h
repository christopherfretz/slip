inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
template<class T> struct C{ decltype(af<T>()) k; };
char two(...);
template<class T> decltype(two(typename T::nope(),hit(T(),0))) probe(T);
inline int probe(const B&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
