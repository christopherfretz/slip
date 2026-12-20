template <class T> int f(T t, bool b = false) { return b ? 1 : 0; }
int helper() { return 0; }
int use() { return helper() + f(1, true); }
