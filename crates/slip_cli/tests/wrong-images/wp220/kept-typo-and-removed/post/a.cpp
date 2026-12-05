namespace acme { inline int s() { return 0; } inline int m() { return 1; } }
int u() { return acme::s() + acme::m(); }
