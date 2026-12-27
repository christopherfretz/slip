template<class T> int f() { int n = 1; char b[99] = {}; auto p = (T (*)[n])b; return (*p)[0]; } int main() { return f<int>(); }
