namespace acme { int a() __attribute__((availability(macos, unavailable))); int a() { return 1; } }
int u() { return acme::a(); }
