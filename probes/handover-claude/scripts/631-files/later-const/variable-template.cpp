extern const int k;
template <class T> int v = k;
template int v<int>;
extern const int k = 7;
template int v<long>;
int r() { return v<int> + v<long>; }
