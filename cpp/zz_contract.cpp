#include <cstdio>
bool f() { return 0.1 * 10.0 - 1.0 == 0.0; }
int g() { int r = 0; if (0.1 * 10.0 - 1.0 == 0.0) r = 1; return r; }
double h() { return 0.1 * 10.0 - 1.0; }
int main() { std::printf("f=%d g=%d h=%a\n", f(), g(), h()); }
