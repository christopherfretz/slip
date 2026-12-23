#pragma once
template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
struct Later;
template <class T> int sz(char (*)[sizeof(T)]) { return 7; } template <class T> int sz(...) { return 50; }
template <class T> auto au() { return sz<T>(0); }
template <class T, class U> struct id { using type = U; };
template <class T> struct K { char c[sizeof(au<typename id<T, Later>::type>())]; };
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
