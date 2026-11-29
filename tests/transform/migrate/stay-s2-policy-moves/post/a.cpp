namespace acme {
int dead_decl();
int caller() { return dead_decl(); }
}
constexpr int (*fp)() = &acme::dead_decl;
static_assert(fp != nullptr);
