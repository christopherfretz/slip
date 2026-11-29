namespace legacy {
int external_sym(int x);
extern int external_var;
} namespace acme {
int owned_fn(int x) { return legacy::external_sym(x) + legacy::external_var; }
}
constexpr int (*fp)(int) = &legacy::external_sym;
static_assert(fp != nullptr);
static_assert(sizeof(legacy::external_var) == sizeof(int));
