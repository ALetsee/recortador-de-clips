# Compila el Recortador y le pone el icono. Necesita Rust (x86_64-pc-windows-gnu o msvc) en el PATH.
param([string]$Destino = "$PSScriptRoot\Recortador de Clips.exe")
Set-Location $PSScriptRoot
cargo build --release --bin recortador
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$salida = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\target" }
Copy-Item "$salida\release\recortador.exe" $Destino -Force
& "$PSScriptRoot\icono.ps1" -Exe $Destino
"Listo: $Destino"