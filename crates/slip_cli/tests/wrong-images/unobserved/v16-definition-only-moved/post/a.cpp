namespace legacy { int s(); } namespace acme { int m() { return 1; } int s() { return 0; } } int u() { return legacy::s() + acme::m(); }
