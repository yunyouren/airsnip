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
function Install-ArchiveFiles($name, $prefix, $destination, $entries) {
    $file = Get-ModelFile $name
    $zip = [IO.Compression.ZipFile]::OpenRead($file)
    try {
        foreach ($entry in $entries) {
            $path = "$stage/$destination/$entry"
            [IO.Directory]::CreateDirectory((Split-Path $path)) | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($zip.GetEntry("$prefix/$entry"), $path)
        }
    } finally { $zip.Dispose() }
}
function Get-ModelFile($name) {
    $source = $hashes.$name
    return Get-VerifiedFile $name $source.url $source.sha256
}
try {
    $stage = "$cache/files"
    Install-ArchiveFiles 'runtime.zip' 'onnxruntime/capi' '.' @('onnxruntime.dll','onnxruntime_providers_shared.dll')
    if ($Pack -ne 'formula') {
        Install-ArchiveFiles 'ocr.zip' 'rapidocr_onnxruntime/models' 'models/ocr' @('ch_PP-OCRv4_det_infer.onnx','ch_PP-OCRv4_rec_infer.onnx')
        Copy-Item "$PSScriptRoot/keys.txt" "$stage/models/ocr/keys.txt"
    }
    if ($Pack -in 'all','formula') {
        New-Item -ItemType Directory "$stage/models/formula" | Out-Null
        foreach ($name in 'encoder.onnx','decoder.onnx','image_resizer.onnx','tokenizer.json') {
            Copy-Item (Get-ModelFile $name) "$stage/models/formula/$name"
        }
    }
    if ($Pack -in 'all','translation') {
        foreach ($pair in 'en_zh','zh_en') {
            $folder = "translate-${pair}-1_9"
            Install-ArchiveFiles "$pair.zip" $folder "models/$folder" @('sentencepiece.model','model/config.json','model/model.bin','model/shared_vocabulary.json','README.md')
        }
        Install-ArchiveFiles 'ct-runtime.zip' 'ctranslate2' '.' @('ctranslate2.dll','libiomp5md.dll','cudnn64_9.dll')
        Copy-Item (Get-ModelFile 'translate.dll') "$stage/translate.dll"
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

