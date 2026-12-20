namespace legacy { inline int N(int) { return 7; } }
namespace acme { struct N { int k = 6; }; }
namespace client { using ::acme::N; inline int g() { struct N n; return n.k; } }
int main() { return client::g() + legacy::N(1); }
