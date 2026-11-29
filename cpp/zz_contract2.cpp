#include <cstdio>
constexpr double a = 0.1;
struct S { static constexpr double b = 10.0; };
bool f() { return a * S::b - 1.0 == 0.0; }
double h() { return a * S::b - 1.0; }
int main() { std::printf("f=%d h=%a\n", f(), h()); }
