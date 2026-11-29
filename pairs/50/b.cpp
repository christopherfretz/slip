int g(int);
int f() { g(1); struct L { private: int m; }; return sizeof(L); }
