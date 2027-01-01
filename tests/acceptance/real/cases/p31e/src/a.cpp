// p31e: p31 with classic nesting (namespace legacy { namespace proj {) in place of the nested definition.
namespace legacy {
namespace proj {
namespace {
extern "C" {
int ext_count_();
}
int use() { return ext_count_(); }
}  // namespace
int run() { return use(); }
}  // namespace proj
}  // namespace legacy

extern "C" int ext_count_() { return 0; }
int main() { return legacy::proj::run(); }
