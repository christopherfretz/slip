namespace legacy { extern "C" int cf(int); }
namespace acme { extern "C" { inline int cf(int) { return 0; } } }
int cf(long) { return 2; }
namespace acme { int g() { return cf(1); } }       // kept: finds acme::cf, the same C entity
int main() { return acme::g(); }
