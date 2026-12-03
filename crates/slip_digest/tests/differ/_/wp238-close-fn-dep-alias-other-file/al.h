#pragma once
namespace acme { int h(long); int h(double); }
namespace other { int h(long); int h(double); }
namespace ala = acme;
namespace alo = other;
