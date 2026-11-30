namespace acme { int g() { return 1; } namespace sib { int q() { return 4; } int w() { return 6; } } namespace sub { int y() { return 2; } } }
namespace modern { int k() { return 5; } }
int u() { return acme::g() + acme::sib::q() + modern::k() + acme::sib::w() + acme::sub::y(); }
