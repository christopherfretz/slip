namespace legacy { struct C { static int g(); }; int C::g() { return 1; } int m() { return 2; } }
int u() { return legacy::C::g() + legacy::m(); }
