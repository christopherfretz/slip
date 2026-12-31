namespace legacy { template <class T> struct S { union { T t; char c; }; S(T v) : t(v) {} ~S() { t.~T(); } T g() { return t; } }; }
int main() { return legacy::S<int>(4).g(); }
