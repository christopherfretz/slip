namespace x { extern "C" int c(int = 5); }
namespace y { extern "C" int c(int = 7); }
extern "C" int c(int v) { return v; }
namespace legacy { struct E {}; }
int g() { using y::c; return c(); }
int main() { return g(); }
