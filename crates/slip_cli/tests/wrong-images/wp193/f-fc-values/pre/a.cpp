struct X { friend struct acme; };
namespace legacy { constexpr int g() { return 2; } }
struct acme { static constexpr int g() { return 1; } };
constexpr bool zz_check_0 = acme::g() == 1;
