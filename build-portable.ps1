$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
& ./prepare.ps1
cargo build --manifest-path src-tauri/Cargo.toml --release --features custom-protocol --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw 'Rust build failed; no ZIP produced.' }
New-Item -Force -ItemType Directory release/portable | Out-Null
Copy-Item src-tauri/target/x86_64-pc-windows-msvc/release/zapret-control.exe 'release/portable/Nie serwer zapret.exe' -Force
Copy-Item README.md release/portable/README.md -Force
Copy-Item LICENSE release/portable/LICENSE -Force
Compress-Archive -Path 'release/portable/Nie serwer zapret.exe','release/portable/README.md','release/portable/LICENSE' -DestinationPath 'release/Nie-serwer-zapret-Windows-x64.zip' -Force
Write-Output 'Created release/Nie-serwer-zapret-Windows-x64.zip'
