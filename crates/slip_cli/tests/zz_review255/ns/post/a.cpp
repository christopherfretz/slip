namespace legacy { int s() { return 0; } }
namespace acme { int g(int) { return 1; } }
namespace q { using namespace legacy; int z() { return acme::g(1) + s(); } }
