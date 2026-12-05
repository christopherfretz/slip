namespace legacy { struct C { static int g() { return 1; } static int h() { return 3; } }; }
namespace acme { int m() { return 2; } }
int u() { return legacy::C::g() + legacy::C::h() + acme::m(); }
