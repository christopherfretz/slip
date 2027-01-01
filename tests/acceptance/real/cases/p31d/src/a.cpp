// p31d: p31 with the C-linkage function declared and never called.
namespace legacy::proj {
namespace {
extern "C" {
int ext_count_();
}
}  // namespace
int run() { return 0; }
}  // namespace legacy::proj

int main() { return legacy::proj::run(); }
