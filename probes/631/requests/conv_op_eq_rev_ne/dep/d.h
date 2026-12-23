inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
struct B{}; template<class U> bool operator==(const U&,int){return 0;}
template<class T> struct C{ decltype(af<T>()) k; C(); };
struct No{}; struct Q{}; extern C<int>* pc; template<class T> struct D:C<T>{};
namespace legacy{ } namespace acme{ bool operator==(C<int>,const B&); bool operator!=(C<int>,const B&); }
