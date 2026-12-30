<#
.SYNOPSIS
    Descarga en src-tauri/bin las DLL de ONNX Runtime que se empaquetan con la app.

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

    La gráfica va aparte: el complemento WebGPU de Microsoft (cualquier marca, por
    Direct3D 12) se publica como wheel de PyPI, que es un zip. De ahí salen
    onnxruntime_providers_webgpu.dll y el dxcompiler.dll que necesita; la carpeta
    D3D12 no, que solo vale con Windows en modo de desarrollador.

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

$GpuVersion = "0.6.0"
$GpuUrl     = "https://files.pythonhosted.org/packages/0e/12/25312b2220bdf969a6cdc937e0faad9d6456cadbd602e88bced36f1011af/onnxruntime_ep_webgpu-$GpuVersion-py3-none-win_amd64.whl"
# SHA256 del wheel, el que publica PyPI.
$GpuSha256  = "00853E242F74F4B9072E1620BCE9222547C2F988265EB674B5749680C8D62FB9"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot  = Split-Path -Parent $ScriptDir
$BinDir    = Join-Path $RepoRoot "src-tauri\bin"

# Baja un zip, comprueba su huella y deja en bin/ las DLL pedidas.
function Get-Dlls([string]$Nombre, [string]$Url, [string]$Sha256, [string[]]$Dlls) {
    $faltan = $Dlls | Where-Object { -not (Test-Path (Join-Path $BinDir $_)) }
    if (-not $faltan -and -not $Force) {
        Write-Host "[fetch-onnxruntime] Ya existe: $($Dlls -join ', '). Usa -Force para reemplazar." -ForegroundColor Green
        return
    }

    New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
    $Tmp = Join-Path $env:TEMP "$Nombre.zip"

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

    $Extract = Join-Path $env:TEMP "$Nombre-extract"
    if (Test-Path $Extract) { Remove-Item -Recurse -Force $Extract }
    Expand-Archive -Path $Tmp -DestinationPath $Extract -Force

    foreach ($dll in $Dlls) {
        $src = Get-ChildItem $Extract -Recurse -Filter $dll | Select-Object -First 1
        if (-not $src) { throw "El zip no contiene $dll" }
        $dest = Join-Path $BinDir $dll
        Copy-Item $src.FullName $dest -Force
        $i = Get-Item $dest
        Write-Host ("[fetch-onnxruntime] {0} {1} ({2:N0} MB)" -f $dest, $i.VersionInfo.ProductVersion, ($i.Length / 1MB)) -ForegroundColor Green
    }

    Remove-Item $Tmp -Force
    Remove-Item -Recurse -Force $Extract
}

Get-Dlls "onnxruntime-win-x64-$Version" $Url $Sha256 @("onnxruntime.dll")
Get-Dlls "onnxruntime-ep-webgpu-$GpuVersion" $GpuUrl $GpuSha256 @("onnxruntime_providers_webgpu.dll", "dxcompiler.dll")
