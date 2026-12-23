#pragma once
template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
struct Later;
template <class T> concept Full = sizeof(T) > 0;
template <class T, class U> struct id { using type = U; };
template <class T> struct K { char c[Full<typename id<T, Later>::type> ? 1 : 2]; };
template <class T> int sel(T*) { return 50; }
template <Full T> int sel(T*) { return 7; }
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
