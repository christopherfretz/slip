template <class T> int f(T, int n = sizeof(T)) { return n; }
template <> int f<int>(int, int n) { return n; }
int c = f(1);
