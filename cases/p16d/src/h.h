#pragma once
using namespace acme;                  // a header nominates the to-namespace at file scope
namespace legacy {
namespace vend { struct Date; }        // owned code forward-declares into the read-only namespace
namespace proj { struct Rec { int v; }; }
}
