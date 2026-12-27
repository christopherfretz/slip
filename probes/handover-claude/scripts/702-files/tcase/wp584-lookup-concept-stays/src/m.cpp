namespace legacy { struct A {}; int f(void*); }
namespace legacy { template<class T> concept C = requires(T t) { f(t); }; template<class T> int call(T) { return C<T> ? 9 : 4; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }