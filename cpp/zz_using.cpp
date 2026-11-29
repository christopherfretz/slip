// Root "b::on"(7) = true holds for the C++ call b::on(7) (it calls a::on(int)).
// The checker applies it to b::on(7L) (calls b::on(long)) and proves decided(true).
#include <cstdio>
namespace a { bool on(int) { return true; } }
namespace b { using a::on; bool on(long) { return false; } }
int f() { if (b::on(7)) return 1; return 2; }
int g() { if (b::on(7L)) return 1; return 2; }
int main() { std::printf("b::on(7)=%d f=%d g=%d\n", (int)b::on(7), f(), g()); }
