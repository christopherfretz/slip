#include <cstdio>
constexpr bool K = true;
int x = 1, y = 2; int* px = &x; int arr[2] = {1, 2};
#if EDIT
decltype(auto) b9() { return (x); }
decltype(auto) b10() { return *px; }
int b11() { arr[0] = 1; decltype(auto) r = arr[0]; r = 5; return arr[0]; }
#else
decltype(auto) b9() { return K ? (x) : 1; }
decltype(auto) b10() { return K ? *px : 1; }
int b11() { arr[0] = 1; decltype(auto) r = K ? arr[0] : 1; r = 5; return arr[0]; }
#endif
int u9() { x = 1; const auto& r = b9(); x = 9; return r; }
int u10() { x = 1; const auto& r = b10(); x = 9; return r; }
int main() { printf("EDIT=%d u9=%d u10=%d b11=%d\n", EDIT, u9(), u10(), b11()); }
