// p74b: p74 with the step "stay legacy::proj::DATA": a variable of an unnamed struct type at namespace scope in legacy::proj (a table of test data).
namespace legacy::proj {
const struct { int id; bool on; } DATA[] = { {1, true}, {2, false} };
int count() { int n = 0; for (const auto& d : DATA) n += d.on; return n; }
}  // namespace legacy::proj
int main() { return legacy::proj::count() - 1; }
