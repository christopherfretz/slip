int f();
inline int a = f();
struct S { static inline int b = f(); };
int c = f();
inline int k = 3;
int u() { return k; }
