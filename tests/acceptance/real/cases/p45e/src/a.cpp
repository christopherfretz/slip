// p45e: an alias of a C function the unit defines, and one named by a string the unit does not declare.
extern "C" int impl(int x) { return x; }
extern "C" int other(int) __attribute__((alias("impl")));
namespace legacy::proj {
struct Item { int v = 1; };
inline int run() { return other(Item{}.v); }
}  // namespace legacy::proj
int main() { return legacy::proj::run() == 1 ? 0 : 1; }
