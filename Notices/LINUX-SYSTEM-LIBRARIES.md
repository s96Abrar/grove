# System libraries used by the Linux preview

The Linux preview is distributed as source only (docs/LINUX.md). Nothing here is bundled: the libraries below are found and linked dynamically from the system that builds Stirro. Each library keeps its own license, and the license texts come with the packages on your system (for example `/usr/share/doc/<package>/copyright` on Debian and Ubuntu).

| Library | Used for | License (upstream summary) |
|---|---|---|
| GTK 4 | Window, widgets, dialogs and the main loop | LGPL-2.1-or-later |
| VTE (`libvte-2.91-gtk4`) | Terminal emulation | LGPL-3.0-or-later |
| GLib, GIO | Main loop, signals, processes, settings | LGPL-2.1-or-later |
| Pango | Text layout | LGPL-2.1-or-later |
| GDK-Pixbuf | Image loading | LGPL-2.1-or-later |
| Cairo | 2D drawing | LGPL-2.1 or MPL-1.1 |
| Graphene | Vector math used by GTK | MIT |

Programs that Stirro runs as separate processes, which are not linked into it:

| Program | Used for | License (upstream summary) |
|---|---|---|
| tmux | Keeps terminal sessions alive | ISC |
| Git | Worktrees, status and branches | GPL-2.0 |

The license summaries are as stated by the upstream projects at the time of writing; check the packages installed on your system for the exact text.
