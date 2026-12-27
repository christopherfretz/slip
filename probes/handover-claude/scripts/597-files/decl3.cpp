template<class T> concept C = sizeof(T) > 1;
template<class T> concept D = C<T> && true;
template<C T> void f(T);
void g(C auto x);
template<class T> requires C<T> void h(T);
C auto cv = 1;
bool cb = C<int>;
struct A { int x; int y; struct { int z; } in; };
A a1 = { .x = 1, .y = 2 };
A a2 = { .in = { .z = 1 } };
A a3 = { .in.z = 1 };
unsigned long off = __builtin_offsetof(A, in.z);
template<class T> T mk() { return T{ .x = 1 }; }
template<class T> struct G { G(T); };
template<class T> G(T*) -> G<T>;
struct B { int m; void n(); void n(int); };
struct BD : private B { using B::m; using B::n; };
template<class T> struct TD : T { using T::x; using B1 = T; using typename T::type; };
