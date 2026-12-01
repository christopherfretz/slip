namespace acme { inline int v = 1; int m() { return 2; } } int u() { return acme::v + acme::m(); }
