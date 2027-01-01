#pragma once
#define SET_TOPIC(NAME)                                   \
namespace {                                               \
    static const char* topic_slot(int) { return NAME; }   \
    enum TopicNamed { TOPIC_SLOT_ = 0 };                  \
}
#define TOPIC() topic_slot(TOPIC_SLOT_)
