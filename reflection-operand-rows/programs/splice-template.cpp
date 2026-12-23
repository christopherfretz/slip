using info = decltype(^^int);
struct S { int a; };
int f();
extern int v;
template<class T> struct CT { };
namespace n { int x(); }

typename [: ^^CT :]<int> s1;  // operand
CT<int> c1;  // control
