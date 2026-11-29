namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct C { operator int() const { return 1; } };
template <class T, class V> void da(T& a, V v) { a = v; }
template void da<int, C>(int&, C);
template void da<lib::E, lib::E>(lib::E&, lib::E);
template void da<lib::A, lib::A>(lib::A&, lib::A);
