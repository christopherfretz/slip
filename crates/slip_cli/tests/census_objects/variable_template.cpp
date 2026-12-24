int f();
template <class T> int v = f();
template <class T> int k = 3;
int u() { return v<int> + k<int>; }
