// p75: a member function of a class of legacy::proj with an empty asm statement (a memory fence written by a
// read-only macro), in a class where another member names a read-only type that is respelled.
#include <vend.h>
namespace legacy::proj {
struct Control {
    vend::Date date(int) const { return vend::Date{}; }
    void clear(int i) { flags[i] = false; WRITE_SYNC(); }
    bool flags[4] = {};
};
}  // namespace legacy::proj
int main() { legacy::proj::Control c; c.clear(1); return c.flags[1] ? 1 : c.date(0).d; }
