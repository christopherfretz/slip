namespace acme { inline int k() { return 9; } inline int v = 2; }
int g() { return acme::k() + acme::v; }
