namespace a { struct S { int g() { return 1; } }; }
template <class T> int call(T t) { return t.g(); }
int u() { return call(a::S{}); }
