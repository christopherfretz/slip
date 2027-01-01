#include "dg.h"
namespace legacy::proj::dg {
int Session::open() { int u = 1; attach_mem_(&u); return u; }
}
int main() { legacy::proj::dg::Session s; return s.open(); }
