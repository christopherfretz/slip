namespace acme { struct __attribute__((availability(android, unavailable))) S { int x; }; }
int u() { acme::S s{1}; return s.x; }
