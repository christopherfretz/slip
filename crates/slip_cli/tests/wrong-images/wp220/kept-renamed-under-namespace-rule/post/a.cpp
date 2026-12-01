namespace acme { inline int s2() { return 0; } inline int m() { return 1; } }
int u() { return acme::s2() + acme::m(); }
