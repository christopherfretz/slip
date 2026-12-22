#define LABEL(expression) label(#expression, expression)
namespace lib {
struct box {
  int w, h;
  int surface() const { return w * h; }
};
}  // namespace lib
int label(const char* text, int v) { return text[2] == 'a' ? v : -1; }
int main() {
  lib::box b{2, 3};
  return LABEL(b.surface()) == 6 ? 0 : 1;
}
