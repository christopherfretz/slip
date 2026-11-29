#include <cstdio>
namespace legacy { int f() { return 1; } }
namespace other { int f() { return 2; } }
using legacy::f;
void fail(const char* s) { std::printf("fail %s\n", s); }
#define M(x) (((x) + [] { using other::f; return (x); }()) ? (void)std::printf("%d\n", (x) + [] { using other::f; return (x); }()) : fail(#x))
int main() {
    M(legacy::f());
}
