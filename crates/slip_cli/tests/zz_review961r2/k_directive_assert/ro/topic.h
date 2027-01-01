#pragma once
#define SET_TOPIC(NAME) namespace { static const char* topic_slot(int) { return NAME; } enum { TOPIC_SLOT_ = 0 }; }
#define TOPIC() topic_slot(TOPIC_SLOT_)
namespace acme { namespace proj { namespace rx { } } }
namespace legacy { namespace proj { namespace rx { using namespace acme::proj::rx; } } }
