# Prepara una versión nueva en la carpeta «publicar»: el instalador (un solo .exe) y version.txt.
# Los dos se suben a una Release de GitHub y los programas ya instalados se actualizan solos.
# Antes de usarlo, sube el número de versión en Cargo.toml.
param([Parameter(Mandatory)][string]$Ffmpeg)
$Ffmpeg = (Resolve-Path $Ffmpeg).Path
if (Test-Path "$PSScriptRoot\rust-local.ps1") { . "$PSScriptRoot\rust-local.ps1" }
Set-Location $PSScriptRoot
$salida = if ($env:CARGO_TARGET_DIR) { "$env:CARGO_TARGET_DIR\release" } else { "$PSScriptRoot\target\release" }
$p = "$PSScriptRoot\publicar"
New-Item -ItemType Directory -Force $p | Out-Null
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.+?)"').Groups[1].Value

cargo build --release --bin recortador --example empaquetar --message-format short
if ($LASTEXITCODE) { exit 1 }
Copy-Item "$salida\recortador.exe" "$salida\programa.exe" -Force
& "$PSScriptRoot\icono.ps1" -Exe "$salida\programa.exe"
& "$salida\examples\empaquetar.exe" "$salida\programa.exe" "$salida\programa.lzms"
if ($LASTEXITCODE) { exit 1 }
& "$salida\examples\empaquetar.exe" $Ffmpeg "$salida\ffmpeg.lzms"
if ($LASTEXITCODE) { exit 1 }

$env:RECORTADOR_PROGRAMA = "$salida\programa.lzms"
$env:RECORTADOR_FFMPEG = "$salida\ffmpeg.lzms"
cargo build --release --bin instalador --features instalador --message-format short
if ($LASTEXITCODE) { exit 1 }
$i = "$p\Instalar-Recortador-de-Clips.exe"
Copy-Item "$salida\instalador.exe" $i -Force
& "$PSScriptRoot\icono.ps1" -Exe $i
[IO.File]::WriteAllText("$p\version.txt", "$version $((Get-FileHash $i).Hash.ToLower())`n")
"Listo: versión $version, $([math]::Round((Get-Item $i).Length / 1MB, 2)) MB"