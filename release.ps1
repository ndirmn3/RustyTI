# Tests, builds and packages RustyTI into releases\RustyTI-Setup-x64.exe (next to this repo folder).
# Needs Rust (stable, MSVC) and Inno Setup 6.
$root = $PSScriptRoot
$env:CARGO_TARGET_DIR = Join-Path $root "..\target"
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH" }
$version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 (ISCC.exe) not found" }

Push-Location $root
try {
    cargo test --release
    if ($LASTEXITCODE) { throw "tests failed" }
    cargo build --release
    if ($LASTEXITCODE) { throw "build failed" }
    $exe = Join-Path $env:CARGO_TARGET_DIR "release\rustyti.exe"
    $out = Join-Path $root "..\releases"
    New-Item -ItemType Directory -Force $out | Out-Null
    & $iscc /Q "/DAppVersion=$version" "/DSourceExe=$exe" "/DOutDir=$out" (Join-Path $root "installer\RustyTI.iss")
    if ($LASTEXITCODE) { throw "installer build failed" }
    Get-Item (Join-Path $out "RustyTI-Setup-x64.exe") | Select-Object FullName, Length
} finally {
    Pop-Location
}
