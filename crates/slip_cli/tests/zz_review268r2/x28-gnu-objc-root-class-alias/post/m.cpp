namespace acme { using T __attribute__((objc_root_class)) = int; int a() { T t = 1; return t; } }
int u() { return acme::a(); }
