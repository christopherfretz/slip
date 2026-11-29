namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct CP { operator int*() const { return nullptr; } };
template <class T> int sub(T t) { return t[0]; }
int s1 = sub(CP{});
int s2 = CP{}[1];
