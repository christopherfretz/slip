namespace legacy { int k(){return 7;} }
namespace other { namespace acme { int k(); } }
using namespace other;
int g(){return legacy::k();}
