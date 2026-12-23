#pragma once
template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
extern "C" void _exit(int); inline int n = 7;
template <class T> struct D { constexpr D() {} ~D(); };
template <class T> D<T>::~D() { if (sizeof(T) == 4) _exit(n); _exit(50); }
template <class T> struct St { static D<T> v; };
template <class T> D<T> St<T>::v;
template <class T> auto touch() { return &St<T>::v; }
template <class T> struct K { char c[sizeof(touch<dep_t<T, int>>())]; };
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
