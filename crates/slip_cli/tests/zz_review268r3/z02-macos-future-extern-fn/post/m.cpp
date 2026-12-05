namespace acme { int a() __attribute__((availability(macos, introduced=12))); }
int u() { return acme::a(); }
