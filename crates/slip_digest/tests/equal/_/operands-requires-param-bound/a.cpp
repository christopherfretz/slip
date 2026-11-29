// WP-156 fix round 4 (ruling 3): a requires-expression's parameter in an expression no stream walks (an array bound, a function's local bound) is written by its depth and index, as any parameter in an operand (S6), and never refused as an unwalked local (mutation m12 of fix round 4 showed the special case this pair was for unreachable; it was removed).
namespace legacy {
struct S { int a; };
char rb[requires(S t) { t.a + 1; } ? 1 : 2];
int f() { char b[requires(int t) { t + 1; } ? 4 : 2]; return sizeof(b); }
}
