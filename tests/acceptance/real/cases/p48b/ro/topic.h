#pragma once
#define SET_TOPIC(NAME)                                   \
namespace {                                               \
    static const char* topic_slot(int) { return NAME; }   \
}
#define TOPIC() topic_slot(0)
