namespace acme { template <class T> inline int f(T) { return 2; } }
namespace legacy { inline int f(int) { return 1; } }
namespace client { using legacy::f; inline int g() { return f(1L); } }
int main() { return client::g() + acme::f(1L); }
