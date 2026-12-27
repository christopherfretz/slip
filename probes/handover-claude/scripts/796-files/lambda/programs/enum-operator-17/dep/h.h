#pragma once
namespace acme {
template <bool> struct when {};
template <> struct when<true> { using type = int; };
template <class T, class = typename when<sizeof(T) == 99>::type> constexpr int operator|(T, T) { return 2; }
}
