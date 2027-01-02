// p30e: p30d with a static_assert in place of the using-directive.
namespace {
static_assert(sizeof(int) >= 2, "int has at least 16 bits");
int alpha_entry = reg::add(1);
}
