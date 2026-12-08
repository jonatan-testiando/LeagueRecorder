<#
.SYNOPSIS
    Descarga la onnxruntime.dll que se empaqueta con la app en src-tauri/bin/onnxruntime.dll.

.DESCRIPTION
    Mismo patrón que fetch-ffmpeg.ps1: binario pesado que se obtiene en local o en
    CI y se ignora en git. Se usa la release oficial de Microsoft
    (github.com/microsoft/onnxruntime, build CPU para Windows x64) con versión y
    SHA256 fijados aquí: una versión nueva se sube a mano, nunca sola.

    Por qué la 1.30.0: es la misma que el onnxruntime de
    python_scripts/requirements.txt, así Rust y Python ejecutan los modelos con el
    mismo runtime mientras convivan. El crate `ort` (feature `load-dynamic`,
    `api-30`) no enlaza ni descarga nada al compilar: carga esta DLL al arrancar la
    inferencia (ver src-tauri/src/onnx.rs).

    Del zip solo hace falta onnxruntime.dll: los providers extra (CUDA, TensorRT)
    no vienen en el build CPU y las cabeceras/.lib son para enlazar en C++.

.EXAMPLE
    pwsh scripts/fetch-onnxruntime.ps1
    pwsh scripts/fetch-onnxruntime.ps1 -Force     # reemplaza la que ya hubiera
#>
[CmdletBinding()]
param(
    [switch]$Force
)

$ErrorActionPreference = "Stop"

$Version = "1.30.0"
$Url     = "https://github.com/microsoft/onnxruntime/releases/download/v$Version/onnxruntime-win-x64-$Version.zip"
# SHA256 del zip, el mismo que publica GitHub para el asset de la release.
$Sha256  = "C6BA983BAF5681AF108599675D2A89C2D145512D02DE28AED0BFF177CD0BA949"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot  = Split-Path -Parent $ScriptDir
$BinDir    = Join-Path $RepoRoot "src-tauri\bin"
$Dest      = Join-Path $BinDir "onnxruntime.dll"

if ((Test-Path $Dest) -and -not $Force) {
    $mb = (Get-Item $Dest).Length / 1MB
    Write-Host ("[fetch-onnxruntime] Ya existe {0} ({1:N0} MB). Usa -Force para reemplazarla." -f $Dest, $mb) -ForegroundColor Green
    exit 0
}

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
$Tmp = Join-Path $env:TEMP "onnxruntime-win-x64-$Version.zip"

Write-Host "[fetch-onnxruntime] Descargando $Url ..."
Invoke-WebRequest -Uri $Url -OutFile $Tmp

# Sin esta comprobación estaríamos metiendo un binario de terceros en el
# instalador a ciegas.
Write-Host "[fetch-onnxruntime] Verificando SHA256..."
$actual = (Get-FileHash $Tmp -Algorithm SHA256).Hash
if ($actual -ne $Sha256) {
    Remove-Item $Tmp -Force
    throw "SHA256 no coincide. Esperado: $Sha256 / Descargado: $actual"
}
Write-Host "[fetch-onnxruntime] SHA256 OK: $actual" -ForegroundColor Green

$Extract = Join-Path $env:TEMP "onnxruntime-extract"
if (Test-Path $Extract) { Remove-Item -Recurse -Force $Extract }
Expand-Archive -Path $Tmp -DestinationPath $Extract -Force

$src = Get-ChildItem $Extract -Recurse -Filter "onnxruntime.dll" | Select-Object -First 1
if (-not $src) { throw "El zip no contiene onnxruntime.dll" }
Copy-Item $src.FullName $Dest -Force

Remove-Item $Tmp -Force
Remove-Item -Recurse -Force $Extract

$ver = (Get-Item $Dest).VersionInfo.ProductVersion
$mb = (Get-Item $Dest).Length / 1MB
Write-Host ("[fetch-onnxruntime] Instalada en {0} ({1:N0} MB)" -f $Dest, $mb) -ForegroundColor Green
Write-Host "[fetch-onnxruntime] onnxruntime $ver"
