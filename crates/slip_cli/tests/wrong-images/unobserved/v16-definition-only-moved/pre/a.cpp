namespace legacy { int s(); int m() { return 1; } } int legacy::s() { return 0; } int u() { return legacy::s() + legacy::m(); }
