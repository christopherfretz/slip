namespace legacy { struct B { int m() { return 4; } }; }
struct Z {};
template <class T> struct A {};
template <class T> struct M : A<T> {};
template <class T> struct O {
struct P {};
struct L : Z, legacy::B {};
static int g() { L l; return l.legacy::B::m(); }
};
int main() { return O<int>::g(); }
