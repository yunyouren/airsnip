param([string]$Compiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe")
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot/.."
$version = (Select-String '^version = "([^"]+)"' Cargo.toml)[0].Matches[0].Groups[1].Value
if ($env:GITHUB_REF_TYPE -eq 'tag' -and $env:GITHUB_REF_NAME -ne "v$version") { throw 'Tag/version mismatch' }
cargo build --release --locked --manifest-path native/Cargo.toml --target-dir target
if ($LASTEXITCODE) { throw 'Engine build failed' }
$env:AIRSNIP_ENGINE=(Resolve-Path target/release/airsnip-engine.exe).Path
cargo build --release --locked
if ($LASTEXITCODE) { throw 'App build failed' }
$out = 'dist/AirSnip-OCR'
if (Test-Path $out) { throw 'Move previous dist/AirSnip-OCR before packaging' }
New-Item -ItemType Directory $out | Out-Null
Copy-Item target/release/airsnip.exe "$out/AirSnip-OCR.exe"
Copy-Item target/release/airsnip.exe "dist/airsnip-v$version-win-x64.exe"
Copy-Item LICENSE,THIRD-PARTY.md,packaging/engine.txt,packaging/Apache-2.0.txt $out
& $Compiler "/DVersion=$version" packaging/airsnip.iss
if ($LASTEXITCODE) { throw 'Inno Setup failed' }
