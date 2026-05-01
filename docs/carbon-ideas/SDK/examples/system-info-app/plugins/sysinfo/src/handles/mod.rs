//! Long-lived resources surfaced as `Handle<T>` to the TS layer.

mod process_watcher;

pub use process_watcher::{ProcessWatcher, WatcherTx};
