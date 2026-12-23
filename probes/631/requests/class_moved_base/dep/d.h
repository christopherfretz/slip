inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; C(){} };
template<class T> struct D:C<T>{ D(){} };
template<class T> constexpr int cf(){ return sizeof(D<T>); }
struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}
namespace legacy{ } namespace acme{ int hit(D<int>); }
