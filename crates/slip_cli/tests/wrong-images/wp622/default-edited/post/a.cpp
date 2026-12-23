namespace x { extern "C" int c(int = 5); }
namespace y { extern "C" int c(int = 8); }
extern "C" int c(int v) { return v; }
namespace acme { struct E {}; }
int main() { return y::c(); }
