inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U,class V,class W> int hit(const U&,const V&,const W&){return 0;}
template<class T> struct C{ decltype(af<T>()) k; C(); };
struct No{}; struct Q{}; extern C<int>* pc; template<class T> struct D:C<T>{};
namespace legacy{ } namespace acme{ template<class T> int hit(const B&,T,C<int>); }
