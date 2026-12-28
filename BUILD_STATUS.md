# Build status

Version 1.0.0 is under development. This source snapshot is not a verified release.

## Implemented

The Tauri interface includes overview, live and gaming views, connection checks, DNS tests, Windows Wi-Fi information, TCP connection counts, event marking, local JSON reporting, settings and an evidence-based troubleshooting view. Interface counters are sampled through sysinfo and IPv4 ICMP uses Windows IP Helper. SQLite stores samples and events. The tray provides pause, resume, open and exit actions, with optional close-to-tray monitoring.

## Verification

The frontend production build and three deterministic frontend tests passed. Rust was installed for this build attempt. The local Rust check failed because the MSVC linker and C++ build tools are absent. Git for Windows supplies a different link.exe on PATH, which cannot link MSVC targets. The Windows GitHub Actions workflow has been started and its result must be checked before release.

## Remaining work

The speed test is disabled until an authorized test server is integrated. Per-process bandwidth, loaded-latency testing, session profiles, compact overlay, notifications, advanced spike correlation, full report exports and database backup/restore remain incomplete. Adapter selection currently follows observed traffic and can select virtual interfaces. Windows integration tests, resource benchmarks, screenshots, installer verification and release publication remain outstanding. Do not use this snapshot as a production release.
