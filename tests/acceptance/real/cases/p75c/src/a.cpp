// p75c: p75 with the respelled member after the asm statement, so the respelling does not move the asm statement.
#include <vend.h>
namespace legacy::proj {
struct Control {
    void clear(int i) { flags[i] = false; WRITE_SYNC(); }
    vend::Date date(int) const { return vend::Date{}; }
    bool flags[4] = {};
};
}  // namespace legacy::proj
int main() { legacy::proj::Control c; c.clear(1); return c.flags[1] ? 1 : c.date(0).d; }
