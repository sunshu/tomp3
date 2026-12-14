# Generates short sample videos in many container/codec combinations for testing.
# Needs a full ffmpeg build (not the minimal sidecar). Usage:
#   .\scripts\gen-testdata.ps1 -Ffmpeg C:\path\to\ffmpeg.exe
param(
    [Parameter(Mandatory)] [string]$Ffmpeg,
    [string]$OutDir
)
$ErrorActionPreference = 'Stop'
# $PSScriptRoot is empty inside param() defaults on Windows PowerShell 5.1
if (-not $OutDir) { $OutDir = Join-Path $PSScriptRoot '..\testdata' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$v = @('-f', 'lavfi', '-i', 'testsrc=size=176x144:rate=15:duration=3')
$a = @('-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000:duration=3')
$a2 = @('-f', 'lavfi', '-i', 'sine=frequency=880:sample_rate=48000:duration=3')

$cases = @(
    @{ n = 'h264_aac.mp4';        args = $v + $a + @('-c:v', 'libx264', '-c:a', 'aac') }
    @{ n = 'mpeg4_opus.mkv';      args = $v + $a + @('-c:v', 'mpeg4', '-c:a', 'libopus') }
    @{ n = 'vp8_vorbis.webm';     args = $v + $a + @('-c:v', 'libvpx', '-c:a', 'libvorbis') }
    @{ n = 'mpeg4_mp3.avi';       args = $v + $a + @('-c:v', 'mpeg4', '-c:a', 'libmp3lame') }
    @{ n = 'flv1_aac.flv';        args = $v + $a + @('-c:v', 'flv1', '-c:a', 'aac', '-ar', '44100') }
    @{ n = 'wmv2_wmav2.wmv';      args = $v + $a + @('-c:v', 'wmv2', '-c:a', 'wmav2') }
    @{ n = 'mpeg2_ac3.ts';        args = $v + $a + @('-c:v', 'mpeg2video', '-c:a', 'ac3') }
    @{ n = 'mpeg2_eac3.m2ts';     args = $v + $a + @('-c:v', 'mpeg2video', '-c:a', 'eac3', '-f', 'mpegts') }
    @{ n = 'mpeg1_mp2.mpg';       args = $v + $a + @('-c:v', 'mpeg1video', '-r', '25', '-c:a', 'mp2') }
    @{ n = 'mpeg4_pcm.mov';       args = $v + $a + @('-c:v', 'mpeg4', '-c:a', 'pcm_s16le') }
    @{ n = 'mpeg4_flac.mkv';      args = $v + $a + @('-c:v', 'mpeg4', '-c:a', 'flac') }
    @{ n = 'mpeg4_dts.mkv';       args = $v + $a + @('-c:v', 'mpeg4', '-c:a', 'dca', '-strict', '-2') }
    @{ n = 'mpeg4_alac.m4v';      args = $v + $a + @('-c:v', 'mpeg4', '-c:a', 'alac', '-f', 'mp4') }
    @{ n = 'h263_amr.3gp';        args = $v + $a + @('-c:v', 'h263', '-c:a', 'libopencore_amrnb', '-ar', '8000', '-ac', '1', '-b:a', '12.2k') }
    @{ n = 'rv10_ac3.rm';         args = $v + $a + @('-c:v', 'rv10', '-c:a', 'ac3') }
    @{ n = 'two_tracks.mp4';      args = $v + $a + $a2 + @('-map', '0:v', '-map', '1:a', '-map', '2:a', '-c:v', 'libx264', '-c:a', 'aac') }
    @{ n = 'no_audio.mp4';        args = $v + @('-c:v', 'libx264') }
    @{ n = 'a&b.mp4';             args = $v + $a + @('-c:v', 'libx264', '-c:a', 'aac') }
    @{ n = '测试 视频 (1).mkv';    args = $v + $a + @('-c:v', 'mpeg4', '-c:a', 'aac') }
    @{ n = 'emoji🎵[x].avi';       args = $v + $a + @('-c:v', 'mpeg4', '-c:a', 'libmp3lame') }
    @{ n = "100%!;'quote.flv";    args = $v + $a + @('-c:v', 'flv1', '-c:a', 'aac', '-ar', '44100') }
)

foreach ($c in $cases) {
    $out = Join-Path $OutDir $c.n
    & $Ffmpeg -hide_banner -v error -y @($c.args) -shortest $out
    if ($LASTEXITCODE -ne 0) { Write-Host "FAILED: $($c.n)" -ForegroundColor Red } else { Write-Host "ok: $($c.n)" }
}
Set-Content -LiteralPath (Join-Path $OutDir 'broken.mp4') -Value 'this is not a video'
