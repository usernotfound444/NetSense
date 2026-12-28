# Architecture

The Tauri process samples interface counters with sysinfo, probes via Windows IP Helper, and stores local samples in SQLite. React polls the in-process snapshot. Windows information commands use fixed PowerShell scripts with no user interpolation.
