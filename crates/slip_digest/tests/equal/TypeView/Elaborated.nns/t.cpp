#include "side.h"
// §4.3 TypeView `Elaborated.nns`: qualified against globally qualified.
namespace n { struct S {}; }
#ifdef B
::n::S v;
#else
n::S v;
#endif
