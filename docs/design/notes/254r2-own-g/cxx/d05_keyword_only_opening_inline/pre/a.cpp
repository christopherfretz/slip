#include "gen/kw.h"
namespace outer { NS legacy { inline int g() { return 1; } } }
int main() { return outer::legacy::g(); }
