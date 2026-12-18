namespace legacy { int s() { return 0; } }
namespace acme { int g(int) { return 1; } }
int z() { using namespace legacy; return acme::g(1) + s(); }
