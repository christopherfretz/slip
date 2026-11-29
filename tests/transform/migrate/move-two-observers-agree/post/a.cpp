namespace acme {
constexpr int m1() { return 1; }
#ifdef HAVE_STAYER
} namespace legacy {
constexpr int s() { return 2; }
} namespace acme {
#endif
constexpr int m2() { return 3; }
}
static_assert(acme::m1() == 1);
#ifdef HAVE_STAYER
static_assert(legacy::s() == 2);
#endif
static_assert(acme::m2() == 3);
