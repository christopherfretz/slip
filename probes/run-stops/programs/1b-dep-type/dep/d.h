#pragma once
namespace std { template <class T> struct tuple_size; template <decltype(sizeof 0) I, class T> struct tuple_element; }
namespace dep { struct P { int a, b; }; template <int I> int get(const P &p) { return I ? p.b : p.a; } }
template <> struct std::tuple_size<dep::P> { static const int value = 2; };
template <decltype(sizeof 0) I> struct std::tuple_element<I, dep::P> { using type = int; };
