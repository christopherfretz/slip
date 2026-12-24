int f();
template <class T> const int v = f();
int u() { return v<int>; }
