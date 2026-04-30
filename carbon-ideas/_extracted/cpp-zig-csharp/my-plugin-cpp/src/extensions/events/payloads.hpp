// =============================================================================
// extensions/events/payloads.hpp — wire-format payloads for events.
//
// Anything that crosses the IPC boundary lives next to the Events impl so
// the codegen can find it by walking one folder. Don't scatter event
// payloads across the crate.
// =============================================================================
#pragma once

#include <cstdint>
#include <string>

#include <nova/serde.hpp>

namespace my_plugin::ext::events {

NOVA_SERIALIZABLE(ClipboardChanged) {
    std::string   contents;
    std::uint64_t timestamp_ms;

    NOVA_FIELDS(
        NOVA_FIELD(contents,     "contents"),
        NOVA_FIELD(timestamp_ms, "timestampMs")  // camelCase on the wire
    )
};

}  // namespace my_plugin::ext::events
