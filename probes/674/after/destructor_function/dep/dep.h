#pragma once
template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
extern "C" void _exit(int);
template <class T> __attribute__((destructor)) void reg() { _exit(sizeof(T) == 4 ? 7 : 50); }
template <class T> auto touch() { return &reg<T>; }
template <class T> struct K { char c[sizeof(touch<dep_t<T, int>>())]; };
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
