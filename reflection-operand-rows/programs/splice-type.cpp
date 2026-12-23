using info = decltype(^^int);
struct S { int a; };
int f();
extern int v;
template<class T> struct CT { };
namespace n { int x(); }

typename [: ^^S :] s1;  // operand
S c1;  // control
