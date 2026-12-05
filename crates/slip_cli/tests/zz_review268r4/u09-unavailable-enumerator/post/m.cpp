namespace acme { enum E { e __attribute__((unavailable)) }; }
int u() { return acme::e; }
