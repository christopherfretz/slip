namespace x { extern "C" int c(int = 7); }
namespace y { extern "C" int c(int = 7); }
extern "C" int c(int v) { return v; }
namespace acme { struct E {}; }
int g() { using x::c; return c(); }
int main() { return g(); }
