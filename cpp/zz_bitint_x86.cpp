static_assert(!((unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1), "c1 is false");
static_assert(!((_BitInt(130))(unsigned __int128)-1 < 0), "c2 is false");
static_assert(!(~(unsigned _BitInt(200))0 == (unsigned _BitInt(200))(unsigned __int128)-1), "c3 is false");
static_assert(!(-(unsigned _BitInt(200))1 == (unsigned _BitInt(200))(unsigned __int128)-1), "c4 is false");
static_assert((_BitInt(128))(unsigned __int128)-1 < 0, "c5 is true");
int f1() { if ((unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }
