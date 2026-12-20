namespace legacy { inline int f(int) { return 2; } }
namespace acme { template <class T> inline int f(T) { return 1; } }
namespace client { using ::acme::f; inline int g() { return f(1); } }
int main() { return client::g(); }
