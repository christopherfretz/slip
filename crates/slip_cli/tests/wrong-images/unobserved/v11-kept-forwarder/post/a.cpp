namespace acme { int s() { return 0; } int m() { return 1; } } namespace legacy { int s() { return acme::s(); } } int u() { return legacy::s() + acme::m(); }
