# Testing

Run `npm test`, `npm run lint` and `npm run build`. Run Rust formatting, Clippy and tests with the Windows MSVC toolchain. The optional local script provides the same commands through its Action parameter.

The Windows workflow builds an installer and checksums using a clean runner. `scripts/windows-qa.mjs` launches the release executable with an isolated data directory, compares Windows counters and ICMP, checks DNS and notification API acceptance, captures redacted screenshots and measures process CPU and memory. It also runs a local TLS speed fixture when OpenSSL is available. Loopback throughput does not measure internet speed.

`scripts/installer-qa.ps1 -Installer <path>` tests a clean per-user installation, same-version reinstall and uninstall. It stops if an existing installation or app data is found. Pass a genuine older installer with `-PreviousInstaller` to test an upgrade. Network interruption and tethering tests require suitable hardware and a controlled connection.
