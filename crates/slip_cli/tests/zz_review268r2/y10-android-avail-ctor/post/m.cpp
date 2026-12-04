namespace acme { struct S { S() __attribute__((availability(android, unavailable))); int x = 1; }; inline S::S() {} }
int u() { acme::S s; return s.x; }
