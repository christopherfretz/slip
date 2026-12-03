namespace legacy::a { constexpr int ka() { return 0; } }
namespace acme::a { constexpr int ga() { return 1; } }
namespace NA = legacy::a;
static_assert(NA::ka() + acme::a::ga() == 1);
