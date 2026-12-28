param(
    [ValidateSet('check','test','clippy','fmt','build','dev','warm')]
    [string]$Action = 'check',
    [string]$ToolRoot = 'D:\MyBuilds\lifeledger\.tools'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$sdk = Join-Path $ToolRoot 'winsdk2'
$llvm = Join-Path $ToolRoot 'llvm\llvm-mingw-20261215-ucrt-x86_64\bin'
$bin = Join-Path $ToolRoot 'bin'
foreach ($required in @("$bin\lld-link.exe", "$bin\clang-cl.exe", "$sdk\crt\lib\x86_64", "$sdk\sdk\lib\um\x86_64")) {
    if (!(Test-Path -LiteralPath $required)) { throw "Missing local build prerequisite: $required" }
}
$env:PATH = "$env:USERPROFILE\.cargo\bin;$bin;$llvm;$env:PATH"
$env:LIB = "$sdk\crt\lib\x86_64;$sdk\sdk\lib\ucrt\x86_64;$sdk\sdk\lib\um\x86_64"
$env:INCLUDE = "$sdk\crt\include;$sdk\sdk\include\ucrt;$sdk\sdk\include\shared;$sdk\sdk\include\um"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = "$bin\lld-link.exe"
$env:CC = 'clang-cl.exe'
$env:CXX = 'clang-cl.exe'
$env:CC_PREFER_CLANG_CL_OVER_MSVC = '1'
$env:AR = 'lib.exe'
$env:RC = 'rc.exe'
$env:CARGO_BUILD_JOBS = '2'
$ErrorActionPreference = 'Continue'
switch ($Action) {
    'check' { cargo check --manifest-path src-tauri/Cargo.toml }
    'test' { cargo test --manifest-path src-tauri/Cargo.toml --locked }
    'clippy' { cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings }
    'fmt' { cargo fmt --manifest-path src-tauri/Cargo.toml }
    'build' { npm.cmd run tauri -- build }
    'dev' { npm.cmd run tauri -- dev }
    'warm' { cargo build --manifest-path src-tauri/Cargo.toml --release --features tauri/custom-protocol }
}
exit $LASTEXITCODE
