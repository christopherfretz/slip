template<class T> int f() { int n = 1; char b[99] = {}; return (*(int (*)[n])b)[0]; } int main() { return f<int>(); }
