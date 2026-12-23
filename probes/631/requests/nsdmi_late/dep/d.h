inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
template<class T> struct S{ int k=af<T>(); };
template<class T> char s(T,decltype(S<T>{}.k)*);
namespace legacy{ } namespace acme{ template<class T,int=sizeof(s(T(),0))> int hit(const B&,T); }
template<class T> constexpr int cf(){ return sizeof(s(T(),0)); }
