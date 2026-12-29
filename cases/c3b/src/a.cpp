#include <boost/config.hpp>
namespace legacy { struct W { int x; }; int use(W w) { return w.x; } }
int main() { return legacy::use(legacy::W{1}); }
