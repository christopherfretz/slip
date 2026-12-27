int h() { int n = 1; char b[99] = {}; auto p = (int (*)[n])b; return sizeof(*p); }
