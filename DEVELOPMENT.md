# Development

Use stable Rust with the x86_64-pc-windows-msvc target, Node.js and the Windows SDK. Run `npm ci` and `npm run tauri dev`.

The optional `scripts/local-rust.ps1` accepts check, test, clippy, fmt, build and dev actions. Its default tool root points to the existing local LLVM and Windows SDK layout used on this development machine. Use `-ToolRoot` to select another compatible layout. Standard Visual Studio build tools remain the portable development path.

The repository excludes generated binaries, databases, QA data and dependency caches.
