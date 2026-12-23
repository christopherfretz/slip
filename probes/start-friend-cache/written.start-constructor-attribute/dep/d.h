#pragma once
template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
inline int n = 7;
template <class T> __attribute__((constructor)) void reg() { n = sizeof(T) == 4 ? 50 : 7; }
template <class T> auto touch() { return &reg<T>; }
template <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
