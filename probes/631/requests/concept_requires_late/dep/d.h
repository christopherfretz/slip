inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
template<class T> concept K=requires(T t){ af<T>(); };
namespace legacy{ } namespace acme{ int hit(const B&,K auto); }
template<class T> constexpr int cf(){ return K<T>; }
