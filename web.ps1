# Builds the browser version into ..\pages, ready to upload to Cloudflare Pages as-is.
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version <the wasm-bindgen version in Cargo.lock>
Set-Location $PSScriptRoot
$out = Join-Path $PSScriptRoot '..\pages'
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }

cargo build --release --target wasm32-unknown-unknown
if ($LASTEXITCODE) { exit $LASTEXITCODE }

New-Item -ItemType Directory -Force $out | Out-Null
Get-ChildItem $out -Force | Remove-Item -Recurse -Force
wasm-bindgen --target web --no-typescript --out-dir $out --out-name rustyti (Join-Path $target 'wasm32-unknown-unknown\release\rustyti.wasm')
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Copy-Item web\index.html, web\_headers, assets\rustyti.png $out
Get-ChildItem $out | Select-Object Name, Length
