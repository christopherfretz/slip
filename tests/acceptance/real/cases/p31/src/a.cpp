// p31: a C-linkage block (functions defined in another language) inside an unnamed namespace in legacy::proj.
namespace legacy::proj {
namespace {
extern "C" {
int ext_count_();
}
int use() { return ext_count_(); }
}  // namespace
int run() { return use(); }
}  // namespace legacy::proj

extern "C" int ext_count_() { return 0; }
int main() { return legacy::proj::run(); }
