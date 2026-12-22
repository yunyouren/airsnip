param([Parameter(Mandatory)][string]$Runtime, [Parameter(Mandatory)][string]$ApacheLicense)
$ErrorActionPreference='Stop'
$root = Split-Path $PSScriptRoot
$sets = [ordered]@{
  runtime = @('onnxruntime.dll','onnxruntime_providers_shared.dll','licenses/onnxruntime.txt')
  ocr = @('models/ocr/keys.txt','models/ocr/ch_PP-OCRv4_det_infer.onnx','models/ocr/ch_PP-OCRv4_rec_infer.onnx')
  formula = @('models/formula/decoder.onnx','models/formula/encoder.onnx','models/formula/image_resizer.onnx','models/formula/tokenizer.json','licenses/rapid_latex_ocr.txt')
  translation = @('translate.dll','licenses/ctranslate2.txt','licenses/en_zh.md','licenses/zh_en.md')
}
foreach ($pair in 'en_zh','zh_en') {
  foreach ($f in 'sentencepiece.model','model/config.json','model/model.bin','model/shared_vocabulary.json') {
    $sets.translation += "models/translate-${pair}-1_9/$f"
  }
}
$hashes = [ordered]@{}
foreach ($id in $sets.Keys) {
  $stage = "$root/dist/packs/$id"
  if (Test-Path $stage) { throw "Use a fresh staging directory: $stage" }
  foreach ($rel in $sets[$id]) {
    New-Item -Force -ItemType Directory (Split-Path "$stage/$rel") | Out-Null
    Copy-Item -LiteralPath "$Runtime/$rel" -Destination "$stage/$rel"
  }
  if ($id -eq 'ocr') {
    New-Item -ItemType Directory "$stage/licenses" | Out-Null
    Copy-Item $ApacheLicense "$stage/licenses/Apache-2.0.txt"
    'PaddlePaddle PP-OCRv4 via RapidAI rapidocr-onnxruntime 1.4.4. Apache-2.0. keys.txt extracted from recognition metadata.' | Set-Content "$stage/licenses/ocr.txt"
  }
  $zip = "$root/dist/models-$id.zip"
  Compress-Archive "$stage/*" $zip -CompressionLevel Fastest
  $hashes[$id] = (Get-FileHash $zip).Hash
}
$hashes | ConvertTo-Json | Set-Content "$PSScriptRoot/models.json" -Encoding ascii
