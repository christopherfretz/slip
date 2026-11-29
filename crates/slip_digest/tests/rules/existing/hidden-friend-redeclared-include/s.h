namespace acme {
template <class T> struct S { friend int hf(S) { return 1; } };
int hf(S<int>);
}
