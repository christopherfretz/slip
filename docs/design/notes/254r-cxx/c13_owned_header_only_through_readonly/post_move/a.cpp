#include "dep/ro.h"
namespace acme { int d3() { return 3; } int mv() { return d3(); } }
