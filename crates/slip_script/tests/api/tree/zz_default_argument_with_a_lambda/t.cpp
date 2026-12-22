template <class T> int f(T v, int x = [] { return 8; }()) { return x; }
template <> int f<char>(char v, int x) { return x + v; }
int c = f('a');
