namespace acme { inline int &cnt() { static int c = 0; return c; } }
int u() { return acme::cnt(); }
