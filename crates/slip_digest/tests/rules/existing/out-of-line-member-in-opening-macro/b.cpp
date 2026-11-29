#define DEF_M(cls) int cls::f() { return 1; }
namespace acme { int x() { return 0; } }
namespace acme { struct C { int f(); }; DEF_M(C) }
