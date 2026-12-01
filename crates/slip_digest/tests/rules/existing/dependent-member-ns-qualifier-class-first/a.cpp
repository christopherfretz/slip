namespace acme { int x() { return 0; } }
namespace legacy { namespace N { int g() { return 1; } } struct B { int g() { return 2; } }; struct D : B { using N = B; }; template <class T> int f(T t) { return t.N::g(); } int k() { return f(D{}); } }
int main() { return legacy::k(); }
