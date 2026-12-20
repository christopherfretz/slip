namespace legacy { template <class T> inline int f(T) { return 1; } inline int f(int) { return 2; } }
namespace client { using legacy::f; inline int g() { return f(1); } }
int main() { return client::g(); }
