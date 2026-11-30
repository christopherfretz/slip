namespace legacy { int g() { return 1; } namespace a { namespace b { int q() { return 4; } } } }
namespace acme { int k() { return 5; } namespace mid { int x() { return 8; } namespace flat {} } }
int u() { return legacy::g() + legacy::a::b::q() + acme::k() + acme::mid::x(); }
