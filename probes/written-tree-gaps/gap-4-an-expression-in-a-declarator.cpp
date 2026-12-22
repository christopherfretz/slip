// An expression in a declarator or a decl-specifier: an array bound, the
// operand of `decltype`, the operand of a noexcept-specifier. Missing: the
// written expression, reached from the declaration.
// Needed by: signature change, extract and inline.
constexpr int g(int a) { return a; }
int a[g(1) + 1];
decltype(g(2)) d;
void h() noexcept(g(3) == 3);
