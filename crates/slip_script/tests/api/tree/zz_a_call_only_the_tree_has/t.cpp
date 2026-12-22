constexpr int f(int x) { return x; }
template <class T, int N> struct P;
template <class T> struct P<T, f(1)> { int m; };
template <class T, int N> int v = 0;
template <class T> int v<T, f(2)> = 1;
int a[f(3)];
int s = sizeof(int[f(4)]);
template <int N> int g() { return N; }
int u = g<f(5)>();
template <> int g<f(6)>() { return 1; }
template int g<f(7)>();
[[deprecated("x")]] void old();
