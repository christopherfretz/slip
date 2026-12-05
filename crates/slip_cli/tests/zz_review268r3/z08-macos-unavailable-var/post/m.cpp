namespace acme { extern int v __attribute__((availability(macos, unavailable))); }
int u() { return acme::v; }
