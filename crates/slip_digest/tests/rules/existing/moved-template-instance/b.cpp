namespace acme {
template <class T> struct S { int v; };
S<int> si;
}
int u() { return acme::si.v; }
