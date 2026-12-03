namespace acme { int y(long) { return 3; } } namespace legacy { int y(int) { return 0; } int m() { return 1; } } int u() { return legacy::y(1) + legacy::m() + acme::y(1L); }
