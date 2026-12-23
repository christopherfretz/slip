#pragma once
template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
struct Later;
template <class T, class = void> struct full { static constexpr int value = 50; };
template <class T> struct full<T, decltype(void(sizeof(T)))> { static constexpr int value = 7; };
template <class T, class U> struct id { using type = U; };
template <class T> struct K { char c[full<typename id<T, Later>::type>::value]; };
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
