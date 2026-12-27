namespace legacy { struct A {}; char f(...); }
namespace legacy { template<class T> int call(T x) { return sizeof(f(x)) + 0; } }
namespace legacy { struct Big { char b[9]; }; Big f(A); }
int main() { return legacy::call(legacy::A{}); }