namespace legacy { inline int f(int) { return 1; } inline int f(long) { return 2; } }
namespace client { inline int g() { using legacy::f; return f(1L); } }
int main() { return client::g(); }
