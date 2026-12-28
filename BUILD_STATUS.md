# Build status

## Scope

NetSense 1.0.0 targets Windows x64. Verification results below distinguish automated checks, local Windows observations and remaining hardware-dependent work.

## Feature checklist

| Area | Implementation | Verification |
| --- | --- | --- |
| Adapter discovery and throughput | Windows IP Helper counters and route selection | Runtime verification pending |
| Latency and gaming | ICMP, jitter, percentiles, timeouts, session summaries and compact window | Unit tests passed |
| Spike analysis and troubleshooting | Evidence-based findings from recent samples | Unit tests passed |
| Hotspot and tethering | Gateway and endpoint comparison with manual event markers | Hardware verification pending |
| Applications | Established TCP connection counts by process | Runtime verification pending |
| Speed tests | User-configured HTTPS endpoints, bounded transfers, cancellation and loaded latency | Runtime verification pending |
| Wi-Fi | Windows WLAN information and explicit nearby survey | Hardware and permission verification pending |
| DNS | Windows resolver and explicit resolver comparisons | Unit tests passed |
| Timeline, charts and reports | Local events, historical ranges, CSV and JSON export, print view | Runtime verification pending |
| Profiles and alerts | Saved preferences, notification cooldowns and session quiet mode | Unit tests passed |
| Storage | SQLite migrations, batched samples, rollups, retention, backup and restore | Unit tests passed |
| Tray and startup | Single instance, opt-in close-to-tray and current-user startup | Windows verification pending |

## Build blockers

The original local MSVC-target build could not find a compatible linker. An existing LLVM MSVC-target linker and Windows SDK were reused without modifying other projects or installing system-wide build tools. The build also exposed Rust type inference and Clippy errors, which were corrected.

## Verification

The local Rust check, Clippy, 11 Rust tests, five frontend tests, lint and TypeScript production build passed. Windows packaging and integration results are recorded after the runtime checks.

## Remaining limitations

Windows hardware and permission-dependent behavior requires further testing. Precise per-process bandwidth is unavailable through the selected connection API. Speed tests require authorized HTTPS endpoints. The installer is unsigned.
