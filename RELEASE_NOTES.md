# NetSense 1.0.0

NetSense is a local-first Windows network monitoring and diagnostic application.

## Included

- Live interface throughput, latency, jitter and observed probe timeouts
- Gaming sessions, spike findings and a compact always-on-top monitor
- DNS diagnostics, Wi-Fi information and user-initiated surveys
- TCP connection counts by process and user-configured HTTPS speed tests
- Local history, reports, profiles, notifications and tray controls
- SQLite backup, restore and retention controls

## Installation

Download the x64 setup executable and SHA256SUMS.txt. Verify the checksum before running the installer. The installer is unsigned. WebView2 is required.

## Limitations

The diagnostic endpoint does not represent in-game server latency. TCP connection counts do not measure per-process bandwidth. Wi-Fi details depend on Windows permissions and hardware. Speed tests require authorized HTTPS endpoints. See BUILD_STATUS.md for tested scenarios and outstanding verification.
