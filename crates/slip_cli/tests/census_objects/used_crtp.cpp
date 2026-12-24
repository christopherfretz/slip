int f();
template <class T> struct Reg { [[gnu::used]] static inline int r = f(); };
struct Y : Reg<Y> { int a; };
