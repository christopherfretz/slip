namespace acme { struct C { int m() const; static int v; }; }          // class placed M
namespace legacy { int C::m() const { return v; } int C::v = 4; }      // its members' opening placed S: ill-formed
int main() { return acme::C{}.m() - 4; }
