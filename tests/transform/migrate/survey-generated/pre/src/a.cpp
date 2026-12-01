namespace legacy {
#include "gen/frag.inc"
}
#include "gen/opens.inc"
#include "gen/req.inc"
int main() { return legacy::frag_val() + legacy::opens_val() + req_val(); }
