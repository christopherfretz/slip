namespace ext { struct E { int e; }; }
namespace legacy { namespace hub { using namespace ::ext; } using namespace hub; struct S { E x; }; }
int main() { return legacy::S{{1}}.x.e; }
