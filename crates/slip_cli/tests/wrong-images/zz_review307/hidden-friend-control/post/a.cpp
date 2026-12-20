namespace legacy { struct X { friend int f(X, long) { return 2; } }; }
namespace acme { inline int f(legacy::X, int) { return 1; } }
namespace client { using ::acme::f; inline int g() { return f(legacy::X{}, 1L); } }
int main() { return client::g(); }
