namespace acme { struct C { static int g() { return 1; } }; int m() { return 2; } }
int u() { return acme::C::g() + acme::m(); }
