#include <cstdio>
enum E0 { A0, B0 };
enum EU { UA = 0xFFFFFFFF };
enum EN { NA = -1, NB = 1 };
enum Eb : bool { F, T };
int f3() { if (UA == -1) return 1; return 2; }
int f5() { if (NA < 0u) return 1; return 2; }
int f9() { if (static_cast<Eb>(2) == T) return 1; return 2; }
volatile int five = 5;
int f10() { if (static_cast<E0>(five) == 5) return 1; return 2; }
int f10c() { if (static_cast<E0>(5) == 5) return 1; return 2; }
constexpr Eb eb2 = static_cast<Eb>(2);
static_assert(eb2 == T);
int main() { std::printf("f3=%d f5=%d f9=%d f10=%d f10c=%d\n", f3(), f5(), f9(), f10(), f10c()); }
