namespace acme { __declspec(dllimport) extern int v; }
int u() { return acme::v; }
