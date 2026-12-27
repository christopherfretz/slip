#define PTR [[gsl::Pointer]]
#include "fwd.h"
namespace legacy {
template<class T> class PTR Ref {
public:
  const T *data = nullptr;
};
}
