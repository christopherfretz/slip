P={}
S='namespace legacy {\nstruct S {};\n}\nint main() { return 0; }\n'
def add(n,x): P[n]=dict(files={'m.cpp':x+S},min=20)
C='#include <compare>\n'
add('t1 <=> of two void pointers',C+'inline bool g(void *a, void *b) { return (a <=> b) < 0; }\n')
add('t2 compare_three_way of two void pointers',C+'inline bool g(void *a, void *b) { return std::compare_three_way()(a, b) < 0; }\n')
add('t3 <=> of two coroutine handles','#include <coroutine>\n')
add('t4 a satisfied check, no library','template <class T> concept c = requires(T a) { a == a; };\ntemplate <class T> requires c<T> int g(T) { return 1; }\ninline int h() { return g(1); }\n')
