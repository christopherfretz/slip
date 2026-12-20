namespace a {
int g(int x) { return x; }
template <class T> int call(T t) { return g(t); }
}
int u() { return a::call(1) + a::call(2L); }
