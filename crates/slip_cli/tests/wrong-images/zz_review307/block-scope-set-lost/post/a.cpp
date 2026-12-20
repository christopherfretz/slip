namespace legacy { inline int f(long) { return 2; } }
namespace acme { inline int f(int) { return 1; } }
namespace client { inline int g() { using ::acme::f; return f(1L); } }
int main() { return client::g(); }
