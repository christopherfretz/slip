namespace legacy {
#ifdef NEVER
constexpr int hidden() { return 0; }
#endif
constexpr int s() { return 1; }
}
static_assert(legacy::s() == 1);
