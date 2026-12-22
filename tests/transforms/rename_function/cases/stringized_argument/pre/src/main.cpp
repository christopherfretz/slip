#define NAMED(call) named(#call, call)
namespace lib {
int scale(int v) { return v * 3; }
}  // namespace lib
int named(const char* text, int v) { return text[5] == 's' ? v : -1; }
int main() { return NAMED(lib::scale(4)) == 12 ? 0 : 1; }
