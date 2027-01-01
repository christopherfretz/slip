// p31a: p31 without the unnamed namespace: the C-linkage block lies directly in legacy::proj.
namespace legacy::proj {
extern "C" {
int ext_count_();
}
int run() { return ext_count_(); }
}  // namespace legacy::proj

extern "C" int ext_count_() { return 0; }
int main() { return legacy::proj::run(); }
