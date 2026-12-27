#include DEP
namespace legacy { namespace v1 { struct S { int v; }; } using namespace v1; }
char (&which(legacy::v1::S *))[7];
char (&which(void *))[50];
asm(".data\n\"\1\3.string \":\n.long 7, 50\n.set \"legacy::v1::S\", 0\n.set \"acme::v1::S\", 4\n.set \"\2\", 0\n.text");
extern int seven asm("\"\1\3.string \"+\"legacy::v1::S\"+\"\2\"");
extern int fifty asm("\"\1\3.string \"+\"acme::v1::S\"+\"\2\"");
int f() { struct legacy::S *p = nullptr; return sizeof(which(p)) == 7 ? seven : fifty; }
int main() { return f(); }
