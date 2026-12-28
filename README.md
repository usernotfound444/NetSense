# NetSense

Understand your connection. NetSense is a local-first Windows network diagnostic utility by B D Chandan Behera.

## Screenshots

![NetSense overview with private fields redacted](docs/screenshots/overview.png)

![NetSense gaming monitor with private fields redacted](docs/screenshots/gaming.png)

## Install

Download the Windows x64 setup executable and SHA256SUMS.txt from the [GitHub release](https://github.com/usernotfound444/NetSense/releases). Verify the checksum with Get-FileHash before opening the installer. The installer is unsigned unless the release notes state otherwise.

## Develop

Install Node.js, stable Rust for x86_64-pc-windows-msvc, the Windows C++ build tools and SDK, and WebView2. Run `npm ci` followed by `npm run tauri dev`. Build with `npm run tauri -- build`.

The optional `scripts/local-rust.ps1` configures a compatible existing LLVM and Windows SDK toolchain. Pass `-ToolRoot` to select its location. This script only sets environment variables for its process.

See [USER_GUIDE.md](USER_GUIDE.md) for operation and [BUILD_STATUS.md](BUILD_STATUS.md) for verification and limitations. NetSense cannot change ISP infrastructure or guarantee faster connections.
