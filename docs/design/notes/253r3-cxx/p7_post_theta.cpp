namespace acme { template <class T> T tf(T); struct C; }
template <class T> T acme::tf(T t) { return t; }
struct acme::C { int k = 2; };
int u() { acme::C c; return acme::tf(c.k); }
int main() { return u(); }
