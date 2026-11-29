#include <cstdio>
int f1() { if ((unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }
int f2() { if ((_BitInt(130))(unsigned __int128)-1 < 0) return 1; return 2; }
int f3() { if (~(unsigned _BitInt(200))0 == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }
int f4() { if (-(unsigned _BitInt(200))1 == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }
int f5() { if ((_BitInt(128))(unsigned __int128)-1 < 0) return 1; return 2; }
bool f6() { return (unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1; }
static_assert(!((unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1));
static_assert(!((_BitInt(130))(unsigned __int128)-1 < 0));
int main() { std::printf("f1=%d f2=%d f3=%d f4=%d f5=%d f6=%d\n", f1(), f2(), f3(), f4(), f5(), f6()); }
