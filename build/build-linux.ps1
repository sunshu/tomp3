# Builds the Linux .deb and AppImage inside Docker. Output goes to release/linux.
# Requires src-tauri/binaries/tomp3-ffmpeg-x86_64-unknown-linux-gnu (see ffmpeg-build/build.ps1).
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$sidecar = Join-Path $root 'src-tauri\binaries\tomp3-ffmpeg-x86_64-unknown-linux-gnu'
if (($args -notcontains '-BaseOnly') -and -not (Test-Path -LiteralPath $sidecar)) { throw "missing $sidecar, run ffmpeg-build\build.ps1 -Target linux first" }

$proxyArgs = @()
foreach ($name in 'HTTP_PROXY', 'HTTPS_PROXY') {
    $value = [Environment]::GetEnvironmentVariable($name)
    if ($value) {
        $value = $value -replace '127\.0\.0\.1|localhost', 'host.docker.internal'
        $proxyArgs += '--build-arg', "$name=$value", '--build-arg', "$($name.ToLower())=$value"
    }
}
$extra = if ($args -contains '-BaseOnly') { @('--target', 'base') } else { @('--output', "type=local,dest=$(Join-Path $root 'release\linux')") }
docker build @proxyArgs -f (Join-Path $PSScriptRoot 'Dockerfile.linux') @extra $root
if ($LASTEXITCODE -ne 0) { throw 'docker build failed' }
