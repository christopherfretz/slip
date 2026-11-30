namespace legacy {
template <class T> struct S { int v; };
S<int> si;
}
int u() { return legacy::si.v; }
