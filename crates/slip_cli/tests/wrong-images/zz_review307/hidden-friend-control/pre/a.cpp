namespace legacy { struct X { friend int f(X, long) { return 2; } }; inline int f(X, int) { return 1; } }
namespace client { using legacy::f; inline int g() { return f(legacy::X{}, 1L); } }
int main() { return client::g(); }
