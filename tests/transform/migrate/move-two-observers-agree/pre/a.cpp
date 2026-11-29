namespace legacy {
constexpr int m1() { return 1; }
#ifdef HAVE_STAYER
constexpr int s() { return 2; }
#endif
constexpr int m2() { return 3; }
}
static_assert(legacy::m1() == 1);
#ifdef HAVE_STAYER
static_assert(legacy::s() == 2);
#endif
static_assert(legacy::m2() == 3);
