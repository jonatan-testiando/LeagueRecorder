<#
.SYNOPSIS
    Descarga el ffmpeg que se empaqueta con la app en src-tauri/bin/ffmpeg.exe.

.DESCRIPTION
    Binario pesado que se obtiene en local y se ignora en git. Es la MISMA
    compilación, con la misma versión y SHA256, que empaqueta
    .github/workflows/release.yml: si se cambia allí, se cambia aquí.

    Tiene que traer libdav1d, porque las grabaciones son AV1. La «essentials» de
    gyan.dev que se usaba antes no lo trae, y con ella leer una partida en
    desarrollo tardaba varias veces más que en la app instalada.

    Para qué se usa ffmpeg en la app (todo lo demás lo hace libobs):
      - recortar la grabación a su duración final al parar   (-c copy)
      - exportar clips y clips de error                      (-c copy)
      - extraer fotogramas JPEG para el generador de dataset
      - leer los fotogramas que analiza la app (minimapa, HUD, barras, oleadas)
      - leer la resolución de un vídeo desde su cabecera

.EXAMPLE
    pwsh scripts/fetch-ffmpeg.ps1
    pwsh scripts/fetch-ffmpeg.ps1 -Force     # reemplaza el que ya hubiera
#>
[CmdletBinding()]
param(
    [switch]$Force
)

$ErrorActionPreference = "Stop"

$Url    = "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-10-31-12-59/ffmpeg-n9.0.2-39-g7adfbe40dc-win64-gpl-9.0.zip"
$Sha256 = "693f3e224bc184b40524a62ca47526cfebaf2504414021b92fe75f677ad868b9"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot  = Split-Path -Parent $ScriptDir
$BinDir    = Join-Path $RepoRoot "src-tauri\bin"
$Dest      = Join-Path $BinDir "ffmpeg.exe"

if ((Test-Path $Dest) -and -not $Force) {
    $mb = (Get-Item $Dest).Length / 1MB
    Write-Host ("[fetch-ffmpeg] Ya existe {0} ({1:N0} MB). Usa -Force para reemplazarlo." -f $Dest, $mb) -ForegroundColor Green
    exit 0
}

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
$Tmp = Join-Path $env:TEMP "ffmpeg-app.zip"

Write-Host "[fetch-ffmpeg] Descargando $Url ..."
Invoke-WebRequest -Uri $Url -OutFile $Tmp

# Sin esta comprobación estaríamos metiendo un binario de terceros en el
# instalador a ciegas.
Write-Host "[fetch-ffmpeg] Verificando SHA256..."
$actual = (Get-FileHash $Tmp -Algorithm SHA256).Hash
if ($actual -ne $Sha256) {
    Remove-Item $Tmp -Force
    throw "SHA256 no coincide. Esperado: $Sha256 / Descargado: $actual"
}
Write-Host "[fetch-ffmpeg] SHA256 OK: $actual" -ForegroundColor Green

$Extract = Join-Path $env:TEMP "ffmpeg-extract"
if (Test-Path $Extract) { Remove-Item -Recurse -Force $Extract }
Expand-Archive -Path $Tmp -DestinationPath $Extract -Force

# Solo ffmpeg.exe: ffprobe y ffplay no los usa nadie (la resolución se lee de la
# cabecera que ffmpeg escribe en stderr, ver proc::video_dimensions).
$src = Get-ChildItem $Extract -Recurse -Filter "ffmpeg.exe" | Select-Object -First 1
if (-not $src) { throw "El zip no contiene ffmpeg.exe" }
Copy-Item $src.FullName $Dest -Force

Remove-Item $Tmp -Force
Remove-Item -Recurse -Force $Extract

$ver = & $Dest -hide_banner -version 2>&1 | Select-Object -First 1
$mb = (Get-Item $Dest).Length / 1MB
Write-Host ("[fetch-ffmpeg] Instalado en {0} ({1:N0} MB)" -f $Dest, $mb) -ForegroundColor Green
Write-Host "[fetch-ffmpeg] $ver"
