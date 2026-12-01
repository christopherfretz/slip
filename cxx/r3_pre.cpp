namespace legacy {
struct It { int *p; int operator*() const { return *p; } It &operator++() { ++p; return *this; } operator int *() const { return p; } };
struct R { int a[2]; It begin() { return It{a}; } It end() { return It{a + 2}; } };
struct K { int v; };
}
namespace ext { inline bool operator!=(legacy::It a, legacy::It b) { return a.p + 1 != b.p; } }
namespace legacy { using ::ext::operator!=; }
int main() { legacy::R r{{3, 4}}; int s = 0; for (int v : r) s += v; return (s == 3 ? 0 : 1) + legacy::K{}.v; }
