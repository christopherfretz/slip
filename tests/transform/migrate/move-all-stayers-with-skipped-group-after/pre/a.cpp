namespace legacy {
constexpr int s() { return 1; }
#ifdef NEVER
constexpr int hidden() { return 0; }
#endif
}
static_assert(legacy::s() == 1);
