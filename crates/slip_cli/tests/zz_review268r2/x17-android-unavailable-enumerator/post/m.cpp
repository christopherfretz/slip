namespace acme { enum E { e __attribute__((availability(android, unavailable))) }; }
int u() { return acme::e; }
