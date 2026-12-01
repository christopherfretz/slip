#include "src/api.h"
namespace legacy {
int move_me() { return 7; }
}
#include "dep/client.h"
int main() { return call_mover() + legacy::only_via_ro(); }
