#pragma once
struct Base { struct X { int m; }; };
struct I { virtual int g(Base::X *) const { return 1; } };
template <class T> struct VS : I { int g(typename T::X *) const { return 2; } };
inline int call(const I &i) { return i.g(nullptr); }
