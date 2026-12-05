struct X { friend struct acme; };
namespace acme { constexpr int g() { return 2; } }
struct acme { static constexpr int g() { return 1; } };
static_assert(acme::g() == 1);
