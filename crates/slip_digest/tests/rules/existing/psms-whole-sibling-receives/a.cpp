namespace legacy { int g() { return 1; } namespace sib { int q() { return 4; } } }
namespace acme { int k() { return 5; } namespace sib { int w() { return 6; } } namespace sub { int y() { return 2; } } }
int u() { return legacy::g() + legacy::sib::q() + acme::k() + acme::sib::w() + acme::sub::y(); }
