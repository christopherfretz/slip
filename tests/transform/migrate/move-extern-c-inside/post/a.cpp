namespace acme {
extern "C" int c_entry() { return 3; }
int caller() { return c_entry(); }
}
int ext_caller() { return acme::c_entry(); }
constexpr int (*fp)() = &acme::c_entry;
static_assert(fp != nullptr);
