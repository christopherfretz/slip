namespace acme { __declspec(dllimport) int a() { return 1; } }
int u() { return acme::a(); }
