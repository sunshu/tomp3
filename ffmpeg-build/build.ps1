# Builds the minimal ffmpeg sidecars with Docker and copies them into
# src-tauri/binaries using the target-triple names Tauri expects.
param(
    [ValidateSet('all', 'linux', 'windows')]
    [string]$Target = 'all',
    # Don't forward HTTP(S)_PROXY into the build, e.g. when using a nearby package mirror.
    [switch]$NoProxy
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$bin = Join-Path $here '..\src-tauri\binaries'
New-Item -ItemType Directory -Force -Path $bin | Out-Null

$map = @{
    linux   = @{ File = 'ffmpeg';     Triple = 'tomp3-ffmpeg-x86_64-unknown-linux-gnu' }
    windows = @{ File = 'ffmpeg.exe'; Triple = 'tomp3-ffmpeg-x86_64-pc-windows-msvc.exe' }
}
$targets = if ($Target -eq 'all') { 'linux', 'windows' } else { , $Target }

# Forward the host proxy (if any) into the build; 127.0.0.1 inside a container is the container itself.
$proxyArgs = @()
foreach ($name in 'HTTP_PROXY', 'HTTPS_PROXY') {
    $value = [Environment]::GetEnvironmentVariable($name)
    if ($value -and -not $NoProxy) {
        $value = $value -replace '127\.0\.0\.1|localhost', 'host.docker.internal'
        $proxyArgs += '--build-arg', "$name=$value", '--build-arg', "$($name.ToLower())=$value"
    }
}

# Optional package mirrors for slow networks, e.g.
#   $env:TOMP3_APK_MIRROR = 'https://mirrors.ustc.edu.cn'; $env:TOMP3_APT_MIRROR = 'mirrors.ustc.edu.cn'
if ($env:TOMP3_APK_MIRROR) { $proxyArgs += '--build-arg', "APK_MIRROR=$env:TOMP3_APK_MIRROR" }
if ($env:TOMP3_APT_MIRROR) { $proxyArgs += '--build-arg', "APT_MIRROR=$env:TOMP3_APT_MIRROR" }

# Download sources on the host so container network hiccups don't break the build.
$sources = Join-Path $here 'sources'
New-Item -ItemType Directory -Force -Path $sources | Out-Null
$downloads = @{
    'ffmpeg-8.1.4.tar.xz' = 'https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz'
    'lame-3.100.tar.gz'   = 'https://deb.debian.org/debian/pool/main/l/lame/lame_3.100.orig.tar.gz'
}
foreach ($name in $downloads.Keys) {
    $file = Join-Path $sources $name
    if (-not (Test-Path -LiteralPath $file)) {
        curl.exe -fsSL --retry 5 -o $file $downloads[$name]
        if ($LASTEXITCODE -ne 0) { Remove-Item -LiteralPath $file -ErrorAction SilentlyContinue; throw "download failed: $name" }
    }
}

foreach ($t in $targets) {
    $out = Join-Path $here "out\$t"
    docker build @proxyArgs -f (Join-Path $here "Dockerfile.$t") --output "type=local,dest=$out" $here
    if ($LASTEXITCODE -ne 0) { throw "docker build failed for $t" }
    Copy-Item -LiteralPath (Join-Path $out $map[$t].File) -Destination (Join-Path $bin $map[$t].Triple) -Force
    $size = (Get-Item -LiteralPath (Join-Path $bin $map[$t].Triple)).Length / 1MB
    Write-Host ("{0}: {1:N2} MB" -f $t, $size)
}
