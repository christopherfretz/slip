struct Agg { int n; };
template <int N> struct A {};
template <class T> int f(A<Agg{Agg{1}}.n + sizeof(T)>) { return 1; }
template <class T> int f(A<Agg(Agg{1}).n + sizeof(T)>) { return 2; }
