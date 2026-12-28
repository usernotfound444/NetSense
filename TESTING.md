# Testing

Run npm test, npm run lint and npm run build. On Windows run cargo fmt --manifest-path src-tauri/Cargo.toml -- --check, cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings and cargo test --manifest-path src-tauri/Cargo.toml --locked. The local toolchain script provides equivalent actions.

The Windows workflow builds the release installer and publishes it as a short-lived Actions artifact with checksums.

## Windows integration checks

Build with npm run tauri -- build, then run node scripts/windows-qa.mjs src-tauri/target/release/netsense.exe .qa-results/run. Close existing NetSense instances first. The script launches its own isolated database, compares Windows counters and ICMP, checks DNS, session persistence, diagnostics, report generation and backup and restore, and measures CPU and memory. It also exercises the compact window and close-to-tray behavior. A local TLS fixture is available when Git OpenSSL is installed or NETSENSE_OPENSSL points to it. Its rates describe loopback traffic only.

The script sets NETSENSE_QA_FILES for its own process to use fixed filenames within the explicit data directory. This bypasses interactive file pickers. NETSENSE_TEST_CA is limited to loopback HTTPS in an explicit data directory. Neither option is needed for normal use.

Run scripts/installer-qa.ps1 -Installer <path> to check per-user installation, standalone launch, reinstall and removal. It refuses existing installations and application data. The AllowWebViewCache switch permits an existing directory containing only the WebView2 cache. Pass a genuine older installer with PreviousInstaller to test an upgrade.

Network interruption, tethering, interactive file pickers and actual toast visibility require controlled hardware or an interactive desktop session. Automated alert tests use synthetic samples.
