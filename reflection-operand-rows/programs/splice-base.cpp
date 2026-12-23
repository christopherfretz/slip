using info = decltype(^^int);
struct S { int a; };
int f();
extern int v;
template<class T> struct CT { };
namespace n { int x(); }

struct D : [: ^^S :] { };  // operand
struct C1 : S { };  // control
