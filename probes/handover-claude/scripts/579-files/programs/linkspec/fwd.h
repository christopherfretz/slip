namespace legacy {
#define BOTH template<class T> int f(T) { return 2; } template<> int f<int>(int); inline int keep() { return f(1); }
BOTH
}
