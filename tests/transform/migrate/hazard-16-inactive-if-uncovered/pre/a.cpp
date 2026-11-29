namespace legacy {
constexpr int mine = 3;
}
static_assert(legacy::mine == 3);
#if 0
constexpr int dead() { return legacy::mine; }
#endif
