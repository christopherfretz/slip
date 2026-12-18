namespace legacy { int g(int) { return 1; } int s() { return 0; } }
namespace q { using namespace legacy; int z() { return g(1) + s(); } }
