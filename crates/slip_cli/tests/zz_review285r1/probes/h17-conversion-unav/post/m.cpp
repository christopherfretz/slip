namespace acme { struct X { __attribute__((availability(android, unavailable))) operator int() { return 1; } }; }
int u() { return acme::X(); }
