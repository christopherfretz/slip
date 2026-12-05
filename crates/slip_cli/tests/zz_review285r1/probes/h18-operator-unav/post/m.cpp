namespace acme { struct X {}; __attribute__((availability(android, unavailable))) int operator+(X, X) { return 1; } }
int u() { return acme::X() + acme::X(); }
