#define AV availability(android, unavailable)
namespace legacy { int a() { return 1; } }
int u() { return legacy::a(); }
