namespace acme { struct N { int k = 6; }; inline int N(int) { return 7; } }
namespace client { using ::acme::N; inline int g() { struct N n; return N(1) + n.k; } }
int main() { return client::g(); }
