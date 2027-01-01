#pragma once
#define SET_TOPIC(NAME) namespace { static const char* topic_slot(int) { return NAME; } enum { TOPIC_SLOT_ = 0 }; }
#define TOPIC() topic_slot(TOPIC_SLOT_)
#define ID(x) x
#define CALL(f) f(0)
namespace acme::proj::rx {}
namespace legacy::proj::rx { using namespace acme::proj::rx; }
