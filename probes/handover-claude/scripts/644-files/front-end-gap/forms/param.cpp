template<class T> int f(int n) { char b[99] = {}; auto p = (int (*)[n])b; return (*p)[0]; } int main() { return f<int>(1); }
