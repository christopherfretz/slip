#pragma once
inline int n=0; inline int next(){ return ++n; }
template<class T> struct X{ static int m; };
template<class T> int X<T>::m=next();
struct F{ int* p; template<class T> F(T):p(&X<T>::m){} };
template<class T> int g2(){ return X<T>::m; } template<class T> int g1(){ return g2<T>(); }
template<class T> auto af(){ return X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<long>); }
