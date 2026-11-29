#include <cstdio>
struct S { int bf : 4; };
constexpr bool K = true;
int x = 1; S s{3};
int before2() { const int& r = K ? x : s.bf; x = 5; return r; }
int after2()  { const int& r = x; x = 5; return r; }
int main() { int a = before2(); x = 1; int b = after2(); std::printf("%d %d\n", a, b); }
