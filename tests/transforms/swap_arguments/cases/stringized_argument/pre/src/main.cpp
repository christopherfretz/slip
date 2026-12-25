#define LABEL(expression) label(#expression, expression)
namespace lib {
inline bool less(int a, int b) { return a < b; }
inline bool greater(int a, int b) { return a > b; }
}  // namespace lib
bool same(bool b) { return b; }
bool label(const char* text, bool v) { return text[10] == 'l' && v; }
int main() { return LABEL(same(lib::less(1, 2))) ? 0 : 1; }
