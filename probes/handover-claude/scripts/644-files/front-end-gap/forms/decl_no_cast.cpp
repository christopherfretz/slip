template<class T> int f() { int n = 1; int a[n]; int (*p)[n] = &a; (*p)[0] = 0; return (*p)[0]; } int main() { return f<int>(); }
