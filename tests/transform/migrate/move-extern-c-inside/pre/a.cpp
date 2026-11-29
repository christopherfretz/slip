namespace legacy {
extern "C" int c_entry() { return 3; }
int caller() { return c_entry(); }
}
int ext_caller() { return legacy::c_entry(); }
constexpr int (*fp)() = &legacy::c_entry;
static_assert(fp != nullptr);
