#pragma once
template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
struct Tag { template <int I> friend constexpr int flag(Tag); };
template <class T> struct Inj { template <int I> friend constexpr int flag(Tag) { return 1; } };
template <class T> struct K { Inj<T> i; };
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
