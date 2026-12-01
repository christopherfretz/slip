namespace acme { int y(long) { return 3; } int y(int) { return 0; } int m() { return 1; } } int u() { return acme::y(1) + acme::m() + acme::y(1L); }
