namespace acme {
#ifdef NEVER
constexpr int hidden() { return 0; }
#endif
} namespace legacy {
constexpr int s() { return 1; }
}
static_assert(legacy::s() == 1);
