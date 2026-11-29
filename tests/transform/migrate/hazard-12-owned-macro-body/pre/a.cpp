namespace legacy {
constexpr int mine = 6;
}
#define GET_MINE() legacy::mine
constexpr int f() { return GET_MINE(); }
constexpr int g() { return GET_MINE() + 1; }
static_assert(f() == 6);
static_assert(g() == 7);
