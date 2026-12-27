template<class T> struct S { int f() { int n = 1; char b[99] = {}; auto p = (int (*)[n])b; return (*p)[0]; } }; int main() { return S<int>().f(); }
