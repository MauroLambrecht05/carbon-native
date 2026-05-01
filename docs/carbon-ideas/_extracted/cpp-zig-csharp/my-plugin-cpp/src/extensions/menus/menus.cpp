// =============================================================================
// extensions/menus/menus.cpp — Menus extension impl.
//
// Each item references a command exposed by this plugin's Commands extension.
// The engine wires click → command call automatically using the same
// permission table that protects direct IPC calls.
// =============================================================================
#include "../../plugin.hpp"

#include <nova/extension.hpp>
#include <nova/menu.hpp>

namespace my_plugin::ext::menus {

class Menus : public nova::ext::Menus {
public:
    explicit Menus(Plugin& p) : plugin_(p) {}

    std::vector<nova::ext::menu::MenuItem> contributions() override {
        using nova::ext::menu::MenuItem;
        using nova::ext::menu::Location;

        const auto id = std::string{plugin_.id()};
        return {
            MenuItem::command()
                .id("clipboard.read")
                .title("Read Clipboard")
                .command(id + ".readClipboard")
                .location(Location::AppMenu("Edit"))
                .group("clipboard").order(10)
                .build(),
            MenuItem::command()
                .id("clipboard.paste-as")
                .title("Paste As\u2026")
                .command(id + ".writeClipboard")
                .location(Location::ContextMenu("editor.text"))
                .when("editorHasSelection")
                .build(),
        };
    }

private:
    Plugin& plugin_;
};

}  // namespace my_plugin::ext::menus

NOVA_EXTENSION(my_plugin::Plugin, my_plugin::ext::menus::Menus);
