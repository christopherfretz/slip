#define ACME_BEGIN namespace acme __attribute__((visibility("hidden"))) {
#define END }
ACME_BEGIN int f() { return 1; } END
int u() { return acme::f(); }
