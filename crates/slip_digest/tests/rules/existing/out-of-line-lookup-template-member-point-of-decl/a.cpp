int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace legacy { template <typename T> struct C { int f(); }; }
namespace legacy { template <typename T> int C<T>::f() { return h(1); } int h(int) { return 2; } }
int main() { legacy::C<int> c; return c.f(); }
