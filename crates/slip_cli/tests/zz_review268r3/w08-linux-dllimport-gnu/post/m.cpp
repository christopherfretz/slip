namespace acme { __attribute__((dllimport)) int a(); }
int u() { return acme::a(); }
