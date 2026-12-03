namespace acme { int g() { extern int s(); return s(); } }
namespace acme { int s() { return 0; } }
