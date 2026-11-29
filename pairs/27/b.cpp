int g(int);
int f() { g(1); return []<class T> requires (sizeof(T) >= 4) (T v) { return 0; }(1); }
