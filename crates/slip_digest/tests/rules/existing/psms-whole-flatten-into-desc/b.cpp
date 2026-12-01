namespace acme { int g() { return 1; } namespace mid { int x() { return 8; } namespace flat { int q() { return 4; } } } }
namespace modern { int k() { return 5; } }
int u() { return acme::g() + acme::mid::flat::q() + modern::k() + acme::mid::x(); }
