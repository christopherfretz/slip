// templates and classes defined at file scope are found declarations too.
namespace legacy { template <class T> T tf(T); struct C; }
template <class T> T legacy::tf(T t) { return t; }
struct legacy::C { int k = 2; };
int u() { legacy::C c; return legacy::tf(c.k); }
int main() { return u(); }
