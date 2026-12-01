namespace legacy { inline int s() { return 0; } inline int m() { return 1; } inline int old() { return 2; } }
int u() { return legacy::s() + legacy::m(); }
