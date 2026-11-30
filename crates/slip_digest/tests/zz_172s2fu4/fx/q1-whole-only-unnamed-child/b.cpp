namespace acme { int g() { return 1; } namespace sub { namespace { int h() { return 2; } } } }
namespace modern { int z() { return 3; } }
int u() { return acme::g() + modern::z() + acme::sub::h(); }
