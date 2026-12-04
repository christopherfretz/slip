namespace acme { [[clang::vecreturn]] int a() { return 1; } }
int u() { return acme::a(); }
