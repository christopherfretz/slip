namespace acme { namespace a { constexpr int g() { return 1; } } namespace L = a; }
static_assert(acme::L::g() == 1);
