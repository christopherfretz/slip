namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
template <class T> concept Eq = requires(T a) { a == a; };
auto cg = [](Eq auto x) { return x == x; };
bool cg1 = cg(lib::A{});
auto th = []<class T>(T x) requires Eq<T> { return x + x; };
lib::A th1 = th(lib::A{});
