namespace legacy { int g(int x) { return x; } }
namespace L = legacy;
int user() { return L::g(1); }
