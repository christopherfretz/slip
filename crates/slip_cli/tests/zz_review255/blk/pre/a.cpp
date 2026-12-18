namespace legacy { int g(int) { return 1; } int s() { return 0; } }
int z() { using namespace legacy; return g(1) + s(); }
