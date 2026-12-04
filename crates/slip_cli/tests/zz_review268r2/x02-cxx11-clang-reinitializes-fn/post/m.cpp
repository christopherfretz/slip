namespace acme { [[clang::reinitializes]] int a() { return 1; } }
int u() { return acme::a(); }
