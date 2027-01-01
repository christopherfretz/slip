// p36m: p36l with the moving namespace spelled in full at file scope and nothing found through it.
namespace legacy::proj::req { inline int k() { return 1; } }
namespace legacy::proj { struct Kept; }
using namespace legacy::proj::req;
int main() { return legacy::proj::req::k() == 1 ? 0 : 1; }
