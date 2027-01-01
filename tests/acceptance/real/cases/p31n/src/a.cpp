// p31n: control for p31: a C++17 nested namespace definition that holds an unnamed namespace, no C-linkage block.
namespace legacy::proj {
namespace {
int helper() { return 1; }
}  // namespace
int use() { return helper(); }
}  // namespace legacy::proj

int main() { return legacy::proj::use() == 1 ? 0 : 1; }
