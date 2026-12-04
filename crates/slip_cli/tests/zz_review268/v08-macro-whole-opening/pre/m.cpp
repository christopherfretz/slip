#define LEGACY_BEGIN namespace legacy __attribute__((visibility("hidden"))) {
#define END }
LEGACY_BEGIN int f() { return 1; } END
int u() { return legacy::f(); }
