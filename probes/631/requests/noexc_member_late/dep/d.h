inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
struct S{ template<class T> S(T) noexcept(sizeof(af<T>())==1); };
namespace legacy{ } namespace acme{ template<class T,bool=noexcept(S(T()))> int hit(const B&,T); }
template<class T> constexpr int cf(){ return noexcept(S(T())); }
