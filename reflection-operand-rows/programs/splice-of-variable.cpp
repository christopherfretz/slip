using info = decltype(^^int);
struct S { int a; };
int f();
extern int v;
template<class T> struct CT { };
namespace n { int x(); }
constexpr info rs = ^^S, rf = ^^f, rv = ^^v, rt = ^^CT, rn = ^^n, ra = ^^S::a;
typename [: rs :] s1;  // type
int h1() { return [: rf :](); }  // expression-function
int h2() { return [: rv :]; }  // expression-variable
int h3() { return [: rn :]::x(); }  // namespace
typename [: rt :]<int> s2;  // template
int h4(S s) { return s.[: ra :]; }  // member
constexpr info c1 = rs;  // control
