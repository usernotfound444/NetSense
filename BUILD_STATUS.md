# Build status

## Release scope

NetSense 1.0.0 targets Windows 11 x64. The installer is unsigned. The release is a prerelease because hardware-dependent and interactive verification remains outstanding.

## Feature checklist

| Area | Implementation and verification |
| --- | --- |
| Adapter monitoring | Windows IP Helper counters, automatic route selection and manual adapter selection. Local Windows counter reads bracketed the application sample. |
| Live rates and history | Monotonic counter differences, bounded history, charts and interface usage. Counter resets and long gaps have deterministic tests. |
| Latency and gaming | IPv4 ICMP, percentiles, jitter, timeouts, named sessions, session reports and compact window. Windows probes and session completion verified. |
| Spike analysis | Recent threshold events, gateway and traffic evidence, Wi-Fi signal where enabled, nearby timeline events and heuristic confidence. Synthetic tests cover recovery and evidence. |
| Hotspot and tethering | Gateway and endpoint checks with manual event markers. Physical tethering remains unverified. |
| Applications | On-demand established TCP connection counts by process. Windows view launched successfully. Precise per-process throughput is unavailable. |
| Speed tests | User-configured authorized HTTPS endpoints, bounded transfers, cancellation, loaded latency and history. Local TLS fixture verified. Internet test server is not bundled. |
| Wi-Fi | Windows WLAN connection details and explicit nearby survey. One connection was returned locally. Survey and other wireless hardware require permission and further testing. |
| DNS and diagnostics | Windows resolver, explicit resolver comparison and staged connection checks. Local DNS and HTTPS checks completed. A single ICMP endpoint can warn while other checks pass. |
| Timeline and reports | Local events, CSV and redacted JSON exports, print view, session comparison and backup and restore. File generation and restore verified with isolated filenames. Interactive file pickers remain unverified. |
| Profiles and alerts | Saved preferences, cooldowns, traffic and latency thresholds, quiet mode and notification API. Synthetic alert tests passed. Windows accepted a test notification. |
| Storage and background | SQLite migrations, batched writes, rollups, retention and deletion controls. Close-to-tray monitoring and single-instance activation verified. Startup registration and visible tray menus require interactive verification. |

## Build blocker resolution

The initial local Rust build could not find a compatible MSVC linker. An existing LLVM MSVC-target linker and Windows SDK were reused without modifying other projects or installing system-wide tools. The local script configures its own process environment. The linker emitted missing debug PDB warnings from the SDK libraries and produced the optimized executable and NSIS installer successfully.

A synchronous compact-window command deadlocked on Windows during runtime testing. Window creation now runs on a blocking task, and the compact window and background monitoring passed the subsequent integration check.

## Automated checks

Rust formatting, check, Clippy with all targets and 13 Rust tests passed. Five frontend tests, ESLint, TypeScript and the Vite production build passed. The optimized Windows x64 NSIS package built successfully. The frontend build reports a bundle-size advisory.

The Windows Actions workflow builds the installer and uploads a checksum artifact. See the [Actions runs](https://github.com/usernotfound444/NetSense/actions/workflows/windows.yml) for the source revision and final release checks.

## Windows integration

Local testing used Windows 11 build 26300, an Intel Core i5-13420H and approximately 15.7 GiB of physical RAM. The application launched, detected the active adapter, returned WLAN connection information and produced nonzero interface rates. Independent Windows counter reads bracketed the application counters. Windows Test-Connection and Resolve-DnsName were also run for comparison.

The test exercised the compact window, close-to-tray monitoring, single-instance activation, TCP connection view, session reports, JSON and CSV exports, SQLite persistence, and backup and restore. Export checks used fixed filenames in an isolated data directory. The Windows notification API accepted a test notification. Visual toast delivery remains unverified.

## Performance

Measurements come from one short local run with 12 logical processors. They are indicative and depend on the device and current traffic.

| Measurement | Observed |
| --- | --- |
| Startup to rendered UI | 1.14 s |
| Paused CPU | 0.012% of machine capacity over 10.9 s |
| Monitoring CPU | 0.096% of machine capacity over 10.8 s |
| Native working set while monitoring | 36.1 MiB |
| App and WebView2 process-tree working set | 492.0 MiB across six WebView2 processes |
| Database and journal growth | 144,200 bytes during the test |
| Estimated ICMP traffic | At least 2,772 IPv4 bytes during the sampled window |

Working sets can double-count shared pages. The ICMP estimate excludes DNS, link overhead and gateway timeouts. The local TLS fixture tested bounded transfers. Its results do not measure internet throughput. Short uploads may yield no loaded-latency samples.

## Packaging

The x64 NSIS installer is named NetSense_1.0.0_x64-setup.exe and is 3,207,241 bytes. Fresh installation, standalone launch with a restricted PATH, same-version reinstall and uninstall passed. Release assets include SHA256SUMS.txt and release notes. The standard installer uses WebView2 and may need internet access to obtain its runtime.

## Remaining verification

A genuine version-to-version upgrade has not been tested because no earlier installer was available. A real network interruption and reconnect, Ethernet and USB tethering, nearby Wi-Fi surveys, interactive file pickers, visible notification delivery and startup registration need controlled manual verification. Synthetic tests cover route-loss and recovery alert logic. The app does not access game telemetry, phone call state or carrier infrastructure.
