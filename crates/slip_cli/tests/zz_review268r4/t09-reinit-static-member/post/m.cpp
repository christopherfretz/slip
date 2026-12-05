namespace acme { struct X { [[clang::reinitializes]] static int a() { return 1; } }; }
int u() { return acme::X::a(); }
