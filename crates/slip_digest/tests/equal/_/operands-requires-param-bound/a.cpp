// WP-156 fix round 4 (ruling 3): a requires-expression's parameter in an expression no stream walks (an array bound, a function's local bound) is named inside the requires-expression only: not written and not refused.
namespace legacy {
struct S { int a; };
char rb[requires(S t) { t.a + 1; } ? 1 : 2];
int f() { char b[requires(int t) { t + 1; } ? 4 : 2]; return sizeof(b); }
}
