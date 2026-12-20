namespace legacy { inline int h(long) { return 2; } }
namespace acme { inline int h(int) { return 1; } }
namespace client { template <class T> int call(T t) { using ::acme::h; return h(t); } inline int g() { return call(1L); } }
int main() { return client::g(); }
