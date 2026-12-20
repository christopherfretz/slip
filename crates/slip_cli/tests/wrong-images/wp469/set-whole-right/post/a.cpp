namespace acme { inline int f(int) { return 1; } inline int f(long) { return 2; } }
namespace client { using ::acme::f; inline int g() { return f(1L); } }
int main() { return client::g(); }
