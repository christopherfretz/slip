int n;
template <class T> struct B { B(int); };
struct D : B<int> { D() : B<int>(1) {} };
[[nodiscard]] int f(int a) { return [a] { return n; }(); }
template <class T> int g();
int h = g<int>();
