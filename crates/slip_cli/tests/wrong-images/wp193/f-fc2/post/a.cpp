struct X { friend struct acme; };
namespace acme { constexpr int g() { return 2; } }
