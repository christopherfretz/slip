namespace legacy { static int s() { return 0; } } namespace acme { int m(); } int ub() { return legacy::s() + acme::m(); }
