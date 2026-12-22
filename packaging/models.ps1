param([ValidateSet('ocr','formula','translation','all')][string]$Pack, [string]$Offline)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
if (!$Pack) {
    Write-Host 'AirSnip OCR | 1 OCR   2 Formula   3 OCR + Translation   4 All   Q Exit'
    $Pack = @{ '1'='ocr'; '2'='formula'; '3'='translation'; '4'='all' }[(Read-Host 'Select')]
    if (!$Pack) { return }
}
$hashes = Get-Content "$PSScriptRoot/models.json" -Raw | ConvertFrom-Json
$cache = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
New-Item -ItemType Directory $cache | Out-Null
$ProgressPreference = 'SilentlyContinue'
function Get-VerifiedFile($name,$url,$digest) {
    Write-Host "Checking $name"
    $file = "$cache/$name"
    if ($Offline) { Copy-Item -LiteralPath "$Offline/$name" -Destination $file }
    else { Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file }
    if ((Get-FileHash -LiteralPath $file).Hash -ne $digest) { throw "SHA256 mismatch: $name" }
    return $file
}
try {
    $ids = @('runtime')
    if ($Pack -ne 'formula') { $ids += 'ocr' }
    if ($Pack -in 'all','formula') { $ids += 'formula' }
    if ($Pack -in 'all','translation') { $ids += 'translation' }
    $stage = "$cache/files"
    foreach ($id in $ids) {
        $name = "models-$id.zip"
        $file = Get-VerifiedFile $name "https://github.com/yunyouren/airsnip/releases/download/v1.2.3/$name" $hashes.$id
        Expand-Archive -LiteralPath $file -DestinationPath $stage -Force
    }
    if ('translation' -in $ids) {
        $url = 'https://files.pythonhosted.org/packages/d4/2b/f2338098f354b32a9bca0992af32c6746975da2f7246b3bcb01fab3aa4f8/ctranslate2-4.9.4-cp312-cp312-win_amd64.whl'
        $file = Get-VerifiedFile 'ct-runtime.zip' $url 'df1bec3e2f3d675e1e3606bbc6be12f69bfb0c060a9c583227758ad2b364f8b0'
        $zip = [IO.Compression.ZipFile]::OpenRead($file)
        try {
            foreach ($dll in 'ctranslate2.dll','libiomp5md.dll','cudnn64_9.dll') {
                [IO.Compression.ZipFileExtensions]::ExtractToFile($zip.GetEntry("ctranslate2/$dll"), "$stage/$dll")
            }
        } finally { $zip.Dispose() }
    }
    Get-ChildItem $stage -Recurse -File | ForEach-Object {
        $dest = Join-Path $PSScriptRoot $_.FullName.Substring(([IO.Path]::GetFullPath($stage)).Length + 1)
        if (!(Test-Path -LiteralPath $dest) -or (Get-FileHash -LiteralPath $dest).Hash -ne (Get-FileHash -LiteralPath $_.FullName).Hash) {
            [IO.Directory]::CreateDirectory((Split-Path $dest)) | Out-Null
            Copy-Item -LiteralPath $_.FullName -Destination $dest -Force
        }
    }
    Write-Host 'Models ready.'
} finally {
    if ((Split-Path $cache -Parent).TrimEnd('\') -eq [IO.Path]::GetTempPath().TrimEnd('\')) {
        Remove-Item -LiteralPath $cache -Recurse -Force
    }
}
