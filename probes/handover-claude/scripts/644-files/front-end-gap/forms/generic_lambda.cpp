int main() { auto l = [](auto) { int n = 1; char b[99] = {}; auto p = (int (*)[n])b; return (*p)[0]; }; return l(1); }
