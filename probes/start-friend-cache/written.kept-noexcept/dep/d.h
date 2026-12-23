#pragma once
template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
struct Later;
template <class T> int sz(char (*)[sizeof(T)]); template <class T> char sz(...);
template <class T> void ne() noexcept(sizeof(sz<T>(0)) == 4) { }
template <class T, class U> struct id { using type = U; };
template <class T> struct K { char c[noexcept(ne<typename id<T, Later>::type>()) ? 1 : 2]; };
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
