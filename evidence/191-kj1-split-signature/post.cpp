namespace legacy { struct Stay {}; }
namespace acme {
template<class T> int f(T, legacy::Stay);
template<class T> int f(T*, legacy::Stay);
}
template<class T> int probe(T x, legacy::Stay y) { return acme::f(x, y); }
