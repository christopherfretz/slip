namespace [[clang::reinitializes]] acme { int a() { return 1; } }
int u() { return acme::a(); }
