int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace acme { template <typename T> struct C { int f(); }; }
namespace acme { int h(int) { return 2; } template <typename T> int C<T>::f() { return h(1); } }
int main() { acme::C<int> c; return c.f(); }
