using info = decltype(^^int);
int f();
struct S { };
template<info R> struct G { };
G<^^f> g1;  // operand, function
G<^^S> g2;  // operand, type
template<int (*F)()> struct H { };
H<f> c1;  // control
