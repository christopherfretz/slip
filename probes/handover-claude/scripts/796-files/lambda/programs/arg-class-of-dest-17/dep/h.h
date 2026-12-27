#pragma once
namespace acme {
template <bool> struct when {};
template <> struct when<true> { using type = int; };
struct S { char c; }; template <class T, class = typename when<sizeof(T) == 99>::type> constexpr int pick(T, int) { return 2; }
}
