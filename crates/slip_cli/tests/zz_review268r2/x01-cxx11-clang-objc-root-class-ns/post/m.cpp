namespace [[clang::objc_root_class]] acme { int a() { return 1; } }
int u() { return acme::a(); }
