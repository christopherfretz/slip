// p75b: p75 without the member that names the read-only type: nothing before the asm statement is respelled.
#include <vend.h>
namespace legacy::proj {
struct Control {
    void clear(int i) { flags[i] = false; WRITE_SYNC(); }
    bool flags[4] = {};
};
}  // namespace legacy::proj
int main() { legacy::proj::Control c; c.clear(1); return c.flags[1] ? 1 : 0; }
