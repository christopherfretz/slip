namespace acme { __declspec(selectany) int a() { return 1; } }
int u() { return acme::a(); }
