namespace N { struct C; inline namespace I { int f(C &); }
struct C { friend int f(C &); private: int q = 1; };
inline namespace I { inline int f(C &c) { return requires { c.q; } ? 1 : 3; } } }
int main() { N::C c; return N::I::f(c); }
