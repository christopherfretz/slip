template <class A, class B> concept eq = requires (const A &a, const B &b) { a == b; b != a; };
bool x = eq<unsigned long, const char *>;
