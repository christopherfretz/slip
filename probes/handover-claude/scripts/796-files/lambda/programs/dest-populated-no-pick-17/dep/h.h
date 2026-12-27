#pragma once
namespace acme {
template <bool> struct when {};
template <> struct when<true> { using type = int; };
template <class T> constexpr int other(T, int) { return 2; }
}
