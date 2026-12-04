namespace acme { int a(int x __attribute__((objc_root_class))) { return x; } }
int u() { return acme::a(1); }
