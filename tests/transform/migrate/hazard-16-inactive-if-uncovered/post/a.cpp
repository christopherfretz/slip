namespace acme {
constexpr int mine = 3;
}
static_assert(acme::mine == 3);
#if 0
constexpr int dead() { return legacy::mine; }
#endif
