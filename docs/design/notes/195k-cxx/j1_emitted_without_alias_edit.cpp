namespace acme { namespace x { struct T { static constexpr int v = 1; }; } }
namespace legacy { namespace x { struct T2 { static constexpr int v = 7; }; } }
namespace L = legacy::x;                                                           // the alias edit was refused later
static_assert(L::T::v == 1);                                                       // the kept row is no longer `Same`
int main() {}
