# file-browser

Click-only filesystem browser for carbon-mini. Demonstrates the
capability-bound `fs.read` + `fs.list` host imports
(`__carbon_fs_list` / `__carbon_fs_read`) without any text input —
navigation is one click to inspect an entry, second click on a
directory to enter it, and the up button to navigate to the parent.

The breadcrumb at the top shows the current path, the scrollable list
shows directory contents (folder vs file is heuristically inferred
from filename, since the runtime currently exposes no `stat`), and a
detail panel under the list reports the selected entry's byte length
and file extension.

The starting path is `C:/Users`. The capability scope in `carbon.toml`
allows reads anywhere under `${USERPROFILE}` (Windows) or `~` (unix),
so the user can walk through the home directory tree freely.
