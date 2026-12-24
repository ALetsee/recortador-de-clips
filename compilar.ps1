# Compila el programa y le pone el icono. Necesita Rust para Windows en el PATH.
param([string]$Destino = "$PSScriptRoot\Recortador de Clips.exe")
if (Test-Path "$PSScriptRoot\rust-local.ps1") { . "$PSScriptRoot\rust-local.ps1" }
Set-Location $PSScriptRoot
cargo build --release --bin recortador --message-format short
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$salida = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\target" }
Copy-Item "$salida\release\recortador.exe" $Destino -Force
& "$PSScriptRoot\icono.ps1" -Exe $Destino
"Listo: $Destino"