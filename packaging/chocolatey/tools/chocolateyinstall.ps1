$ErrorActionPreference = 'Stop'
$packageArgs = @{
    PackageName = 'promptfm'
    Url64bit = 'https://github.com/HishamM1/promptfm/releases/download/v0.1.1/promptfm-x86_64-pc-windows-msvc-v0.1.1.zip'
    UnzipLocation = $PSScriptRoot
    Checksum64 = 'da2af028b494c2769b07875ec4dd0a2ca24368d0164e646273ee5f7d160236f3'
    ChecksumType64 = 'sha256'
}
Install-ChocolateyZipPackage @packageArgs
