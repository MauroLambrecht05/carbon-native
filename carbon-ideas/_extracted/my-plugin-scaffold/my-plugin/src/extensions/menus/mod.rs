//! Extension point: **`nova::ext::Menus`**.
//!
//! Application-menu and context-menu contributions. Each item references a
//! command exposed by this plugin's `Commands` extension; the engine wires
//! the click → command call automatically using the same permission table
//! that protects direct IPC calls.
//!
//! Menu items contributed here merge into the host's menu tree along with
//! contributions from every other plugin. The engine is responsible for
//! ordering and grouping; plugins only declare *what* they want, not
//! *where*.

use nova::ext::Menus;
use nova::ext::menu::{Location, MenuItem};

use crate::plugin::Plugin;

#[nova::extension]
impl Menus for Plugin {
    /// Every contribution returned here gets merged into the host's menu
    /// model. The engine resolves `command` strings at startup and refuses
    /// to mount the host if a referenced command doesn't exist.
    fn contributions(&self) -> Vec<MenuItem> {
        vec![
            MenuItem::command()
                .id("clipboard.read")
                .title("Read Clipboard")
                .command(format!("{}.readClipboard", self.id()))
                .location(Location::AppMenu("Edit"))
                .group("clipboard")
                .order(10)
                .build(),

            MenuItem::command()
                .id("clipboard.paste-as")
                .title("Paste As…")
                .command(format!("{}.writeClipboard", self.id()))
                .location(Location::ContextMenu("editor.text"))
                .when("editorHasSelection")
                .build(),
        ]
    }
}
