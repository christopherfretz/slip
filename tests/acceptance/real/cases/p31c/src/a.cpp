// p31c: p31 without the definition of the C-linkage function in this file.
namespace legacy::proj {
namespace {
extern "C" {
int ext_count_();
}
int use() { return ext_count_(); }
}  // namespace
int run() { return use(); }
}  // namespace legacy::proj

int main() { return legacy::proj::run(); }
