namespace acme { int a() __attribute__((availability(macos, strict, introduced=12))); }
int u() { return acme::a(); }
