#pragma once
namespace legacy { struct B { int n; }; struct R : B { }; inline constexpr int name_of(const B &) { return 1; }
template <class T> constexpr int use(T a) { return name_of(a); } }
