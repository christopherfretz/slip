#define DEF_M(cls) int cls::f() { return 1; }
namespace acme { int x() { return 0; } }
namespace legacy { struct C { int f(); }; DEF_M(C) }
