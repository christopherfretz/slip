#define VIS __attribute__((visibility("hidden")))
namespace VIS legacy { int f() { return 1; } }
int u() { return legacy::f(); }
