# NetSense

Understand your connection. A local-first Windows network diagnostic desktop application by B D Chandan Behera.

## Development

Install Node.js, stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools and the Microsoft WebView2 runtime. Run `npm ci`, then `npm run tauri dev`. Build with `npm run tauri build` on Windows x64.

See BUILD_STATUS.md for verification and limitations. NetSense diagnoses connections and cannot fix ISP infrastructure or guarantee faster internet.
