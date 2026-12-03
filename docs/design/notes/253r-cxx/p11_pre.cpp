namespace legacy { namespace a { constexpr int g() { return 1; } } namespace L = a; }  // owned, moves
static_assert(legacy::L::g() == 1);
