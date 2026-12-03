namespace legacy { namespace det { namespace a { } } using namespace det; }             // dependency, stays
namespace legacy { namespace det { namespace a { constexpr int f() { return 1; } } } }  // owned, moves
static_assert(legacy::a::f() == 1);
