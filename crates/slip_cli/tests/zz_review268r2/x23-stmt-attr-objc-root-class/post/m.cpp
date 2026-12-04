namespace acme { int a() { return 1; } }
int u() { [[clang::objc_root_class]] return acme::a(); }
