#pragma once
#define X 1
namespace acme
#pragma push_macro("X")
#undef X
#define X 2
{
inline int m() { return 0; }
} namespace legacy
#pragma push_macro("X")
#undef X
#define X 2
{
inline int s() { return 0; }
} namespace acme
#pragma push_macro("X")
#undef X
#define X 2
{
inline int m2() { return 0; }
}
#pragma pop_macro("X")
constexpr bool zz_check_0 = X == 1;
