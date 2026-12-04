namespace acme { int a() __attribute__((availability(android, introduced=21, obsoleted=29, replacement="b"))); int a() { return 1; } }
int u() { return acme::a(); }
