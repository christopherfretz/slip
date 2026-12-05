namespace acme { __attribute__((availability(android, introduced=21, obsoleted=29))) int a() { return 1; } }
int u() { return acme::a(); }
