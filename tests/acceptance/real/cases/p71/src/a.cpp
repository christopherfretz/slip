// p71: a class of legacy::proj names a read-only type in a macro that stringizes its argument into a
// static_assert's message (as googletest's MOCK_METHOD does with its parameter list).
#include <vend.h>
#define CHECK_PARENS(T) static_assert(sizeof(T) > 0, #T " should be enclosed in parentheses.")
namespace legacy::proj {
struct Mock {
    CHECK_PARENS(vend::Size);
    vend::Size s;
};
}  // namespace legacy::proj
int main() { legacy::proj::Mock m; return m.s.n; }
