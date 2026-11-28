namespace acme { int g(int x) { return x; } }
namespace L = acme;
int user() { return L::g(1); }
