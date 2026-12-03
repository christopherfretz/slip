#include "gen/kw.h"
namespace outer { NS acme { inline int g() { return 1; } } }
int main() { return outer::acme::g(); }
