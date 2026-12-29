#pragma once
using namespace acme;                  // a header nominates the to-namespace at file scope
namespace acme {
namespace vend { }} namespace legacy { namespace vend { struct Date; }} namespace acme { namespace vend { }        // owned code forward-declares into the read-only namespace
namespace proj { struct Rec { int v; }; }
}
