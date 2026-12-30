$ErrorActionPreference = "Stop"
$dest = Join-Path $PSScriptRoot "../src-tauri/windows-media"
$temp = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid())
New-Item -ItemType Directory -Force $dest, $temp | Out-Null
try {
  $zip = Join-Path $temp "media.zip"
  $url = "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-12-29-12-42/ffmpeg-n8.1.4-54-gc9f829d653-win64-lgpl-shared-8.1.zip"
  Invoke-WebRequest -Uri $url -OutFile $zip
  if ((Get-FileHash $zip).Hash -ne "e7d9a01de4099930fe6f4b9675f75d3ef8050b0e88ad44070afc7dc2f1eabc71") {
    throw "Unexpected FFmpeg checksum"
  }
  Expand-Archive $zip -DestinationPath $temp
  Get-ChildItem $temp -File -Recurse -Include *.dll,ffmpeg.exe,ffprobe.exe,LICENSE.txt | Copy-Item -Destination $dest
} finally {
  Remove-Item $temp -Recurse -Force
}
