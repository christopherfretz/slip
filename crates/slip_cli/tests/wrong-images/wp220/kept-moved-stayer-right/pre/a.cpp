namespace legacy { inline int s() { return 0; } inline int m() { return 1; } }
int u() { return legacy::s() + legacy::m(); }
