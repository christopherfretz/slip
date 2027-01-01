#include "dg.h"
extern "C" void attach_mem_(int* use) { *use = 0; }
namespace legacy::proj::dg {
int Session::open() { int u = 1; attach_mem_(&u); return u; }
}
int main() { legacy::proj::dg::Session s; return s.open(); }
