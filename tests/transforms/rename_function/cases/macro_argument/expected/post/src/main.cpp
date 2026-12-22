#define LARGER(a, b) ((a) > (b) ? (a) : (b))
namespace lib {
constexpr int resize(int v) { return v * 3; }
}  // namespace lib
int main() { return LARGER(lib::resize(4), 11) == 12 ? 0 : 1; }
