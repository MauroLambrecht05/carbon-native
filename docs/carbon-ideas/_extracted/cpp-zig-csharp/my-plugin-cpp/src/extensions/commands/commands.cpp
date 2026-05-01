// =============================================================================
// extensions/commands/commands.cpp — Commands extension impl.
//
// Each `NOVA_COMMAND(...)` line below declares one function exposed to the
// host's TS as `nova.plugins.<id>.<name>`. The macro:
//
//   1. Records the (name, function pointer, permission) tuple in a static
//      registration table for this translation unit.
//   2. Submits the table to the engine inventory via NOVA_EXTENSION at end-
//      of-translation-unit.
//   3. Drops a comment annotation that `nova plugin scan` (libclang-based)
//      reads to harvest type info into the host's generated TS surface.
// =============================================================================
#include "../../plugin.hpp"

#include <nova/extension.hpp>

#include "clipboard.hpp"

namespace my_plugin::ext::commands {

// -----------------------------------------------------------------------------
// Class scoped to this folder. Holds a back-reference to the Plugin (and via
// it, State). Created by the engine when this extension is mounted.
// -----------------------------------------------------------------------------
class Commands : public nova::ext::Commands {
public:
    explicit Commands(Plugin& plugin) : plugin_(plugin) {}

    // ── read_clipboard ───────────────────────────────────────────────────
    NOVA_COMMAND(name = "readClipboard", permission = "allow-read-clipboard")
    nova::Task<std::string> read_clipboard() {
        co_return co_await clipboard::read(plugin_.state());
    }

    // ── write_clipboard ──────────────────────────────────────────────────
    NOVA_COMMAND(name = "writeClipboard", permission = "allow-write-clipboard")
    nova::Task<void> write_clipboard(std::string text, nova::ext::Window& w) {
        co_await clipboard::write(plugin_.state(), std::move(text), w);
    }

    // ── ping ─────────────────────────────────────────────────────────────
    // Sync, no permission. Smoke test for the IPC plumbing.
    NOVA_COMMAND(name = "ping")
    std::string ping(std::string message) { return message; }

private:
    Plugin& plugin_;
};

}  // namespace my_plugin::ext::commands

// Submit the extension to the engine's inventory. Argument is the owning
// Plugin type so the engine knows which plugin's state to pass through.
NOVA_EXTENSION(my_plugin::Plugin, my_plugin::ext::commands::Commands);
