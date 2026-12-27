#pragma once
namespace acme {
template <bool> struct when {};
template <> struct when<true> { using type = int; };
template <class T> constexpr int pick(T *, int) { return 2; }
}
