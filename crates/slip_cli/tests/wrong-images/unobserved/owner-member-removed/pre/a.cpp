namespace legacy { struct C { static int g() { return 1; } }; int m() { return 2; } }
int u() { legacy::C c; (void)c; return legacy::m(); }
