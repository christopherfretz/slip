// An out-of-line member definition is lexically a member of the opening it is written in.
namespace legacy { struct C { int m() const; static int v; }; }        // header opening
namespace legacy { int C::m() const { return v; } int C::v = 4; }      // source opening
int main() { return legacy::C{}.m() - 4; }
