#pragma once
#define X 1
#define PUSHX _Pragma("push_macro(\"X\")")
namespace legacy PUSHX {
#undef X
#define X 2
inline int m() { return 0; }
inline int s() { return 0; }
inline int m2() { return 0; }
}
#pragma pop_macro("X")
constexpr bool zz_check_0 = X == 1;
