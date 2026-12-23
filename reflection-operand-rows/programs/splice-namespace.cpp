using info = decltype(^^int);
struct S { int a; };
int f();
extern int v;
template<class T> struct CT { };
namespace n { int x(); }

int h1() { return [: ^^n :]::x(); }  // operand
int c1() { return n::x(); }  // control
