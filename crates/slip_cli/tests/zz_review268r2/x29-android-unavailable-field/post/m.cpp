namespace acme { struct S { int x __attribute__((availability(android, unavailable))); }; }
int u() { acme::S s; s.x = 1; return 0; }
