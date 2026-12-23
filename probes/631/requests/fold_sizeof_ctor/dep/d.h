inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
struct S{ int i; template<class T> constexpr S(T):i(sizeof(af<T>())){} };
namespace legacy{ } namespace acme{ template<class T,int=sizeof(S(T()))> int hit(const B&,T); }
