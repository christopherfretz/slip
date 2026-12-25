#include "all.h"
namespace legacy { namespace tok {
int spell(Kind k) {
  switch (k) {
#define TOK(X) case X: return 3 + X;
#include "kinds.def"
  default: return 0;
  }
}
} }
