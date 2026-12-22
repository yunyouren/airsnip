# SPDX-License-Identifier: GPL-3.0-only
param([Parameter(Mandatory)] [string]$Headers,[Parameter(Mandatory)] [string]$Runtime)
$ErrorActionPreference='Stop'
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products '*' -property installationPath
if(!$vs){$vs=Get-ChildItem "${env:ProgramFiles(x86)}/Microsoft Visual Studio/*/BuildTools" -Directory|Select-Object -Last 1 -ExpandProperty FullName}
Import-Module "$vs/Common7/Tools/Microsoft.VisualStudio.DevShell.dll"
Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
$exports=dumpbin.exe /nologo /exports "$Runtime/ctranslate2.dll"
if($LASTEXITCODE){throw 'Cannot inspect CTranslate2'}
@('LIBRARY ctranslate2.dll','EXPORTS')+@($exports | ForEach-Object {if($_ -match '^\s*\d+\s+[0-9A-F]+\s+[0-9A-F]+\s+(\?\S+)'){$Matches[1]}}) | Set-Content -Encoding ascii ct.def
lib.exe /nologo /machine:x64 /def:ct.def /out:ct.lib
if($LASTEXITCODE){throw 'Import library'}
cl.exe /nologo /std:c++17 /EHsc /O2 /MD /LD "/I$Headers" "$PSScriptRoot/translate.cpp" ct.lib /link /out:translate.dll
if($LASTEXITCODE){throw 'Translation adapter'}

