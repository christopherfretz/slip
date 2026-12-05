struct Zero { using type = void; static constexpr int value = 0; };
template<class...> using void_t = void;
template<class...> struct E : Zero {};
template<template<class> class> struct FT : Zero {};
template<auto> struct Value {};
struct Base { struct X { template<class> struct Z {}; }; static constexpr int k = 0; };
namespace n { struct S : Base {
#ifndef B
struct X { template<class> struct Z {}; };
static constexpr int k = 0;
#else
struct h { template<class> struct Z {}; };
static constexpr int h7 = 0;
#endif
}; }
template<class T, class = void> struct P { static constexpr int v = 0; };
