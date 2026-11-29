#define S(x) #x
#define XS(x) S(x)
#define V(...) #__VA_ARGS__
#define OBJ legacy::f
const char* a[] = {
S(a  +   b),
S( a ),
S(a/*c*/b),
S(a/*c*/+b),
S("q\"x\\y"),
S('\''),
S('"'),
S(R"(a\b"c)"),
S(u8"x\n"),
S(L'x'),
S(a
  b),
S(f(1, 2)),
S(a->b),
S(x<y<int>>),
S(::legacy::f),
S(operator==),
S(1.0e+10),
S(0x1p-3),
S(a ## b),
S(a \
b),
S(le\
gacy),
S("a" "b"),
S(),
S(  ),
S(a	b),
S("é"),
S(<:),
S(%:),
S(OBJ),
XS(OBJ),
XS(a  +   b),
V(a,b ,  c),
V(),
S(R"x(q)" )x"),
S(\),
S(a ? b : c),
S("\\"),
S("\u00e9"),
S(caf\u00e9),
S(a		+

  b),
S( "x" /**/ ),
S(a\
  +b),
};
