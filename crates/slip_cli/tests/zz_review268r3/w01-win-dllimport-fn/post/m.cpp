namespace acme { __declspec(dllimport) int a(); }
int u() { return acme::a(); }
