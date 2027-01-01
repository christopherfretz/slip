// p30g: p30d's unnamed namespace and using-directive written in a.cpp itself, with no header.
namespace legacy {
namespace proj {
namespace reg {
int registered = 0;
int add(int code) { registered += code; return code; }
}  // namespace reg
namespace {
using namespace reg;
int alpha_entry = add(1);
}  // namespace
}  // namespace proj
}  // namespace legacy

int main() { return legacy::proj::reg::registered == 1 ? 0 : 1; }
