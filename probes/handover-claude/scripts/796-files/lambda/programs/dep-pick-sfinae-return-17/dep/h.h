#pragma once
namespace acme {
template <bool> struct when {};
template <> struct when<true> { using type = int; };
template <class T> constexpr typename when<sizeof(T) == 99>::type pick(T, int) { return 2; }
}
