namespace acme { struct __attribute__((availability(android, introduced=31))) S { static int f(); }; }
int u() { return acme::S::f(); }
