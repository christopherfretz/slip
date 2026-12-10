#define ID(x) x
namespace a {
int g(int x) { return x; }
int u() { return ID(g)(1); }
}
