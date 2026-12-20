template <class T> int f(T t, bool b = false) { return b ? 1 : 0; }
template <> int f<int>(int t, bool b) { return b ? 2 : 3; }
int helper() { return 0; }
int use() { return helper() + f(1); }
