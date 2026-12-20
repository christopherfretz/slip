template <class T> int f(T t, int b = T::value) { return b; }
template <> int f<int>(int t, int b) { return b; }
int helper() { return 0; }
int use() { return helper() + f(1); }
