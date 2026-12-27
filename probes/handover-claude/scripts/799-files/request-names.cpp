int sink(int);
auto second = [](int x) { return sink(x); };                 // closure at namespace scope
template <class F> int apply(F f) { return f(1); }
int outer() { auto a = [](int x) { return sink(x + 1); }; return a(2) + apply([](int z) { return sink(z); }); }
template <class T> requires (sizeof(T) > 1) int constrained(T) { return sink(5); }
template <class T> T &&dv(); struct S {};
int use() { return second(1) + outer() + constrained(3); }
