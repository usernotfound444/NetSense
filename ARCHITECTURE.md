# Architecture

The Tauri application owns a Windows monitoring thread, SQLite connection, tray menu and native notification integration. React polls bounded snapshots. Windows IP Helper supplies interface counters, addresses, routes and ICMP replies. Native WLAN supplies opt-in signal details and user-initiated surveys.

The monitor selects one interface at a time. SQLite writes are batched. Older raw samples are rolled up into minute buckets and retained under the configured data budget. User-initiated operations run on blocking workers.

Speed tests use the Windows curl executable with HTTPS, bounded transfers, cancellation and user-supplied endpoints. No test runs automatically.
