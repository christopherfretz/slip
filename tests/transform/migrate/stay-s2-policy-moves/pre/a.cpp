namespace legacy {
int dead_decl();
int caller() { return dead_decl(); }
}
constexpr int (*fp)() = &legacy::dead_decl;
static_assert(fp != nullptr);
