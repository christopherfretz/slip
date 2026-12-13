namespace legacy {
struct Stay {};
template<class T> int f(T, Stay);
template<class T> int f(T*, Stay);
}
template<class T> int probe(T x, legacy::Stay y) { return legacy::f(x, y); }
