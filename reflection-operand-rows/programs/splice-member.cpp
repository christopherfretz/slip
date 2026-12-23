using info = decltype(^^int);
struct S { int a; };
int f();
extern int v;
template<class T> struct CT { };
namespace n { int x(); }

int h1(S s) { return s.[: ^^S::a :]; }  // operand
int c1(S s) { return s.a; }  // control
