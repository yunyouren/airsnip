[Setup]
AppId=yunyouren.AirSnipOCR
AppName=AirSnip OCR
AppVersion={#Version}
AppPublisher=yunyouren
AppPublisherURL=https://github.com/yunyouren/airsnip
DefaultDirName={localappdata}\Programs\AirSnip-OCR
DisableDirPage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\AirSnip-OCR.exe
OutputDir=..\dist
OutputBaseFilename=AirSnip-OCR-{#Version}-Setup-x64
Compression=lzma2
SolidCompression=yes
SetupIconFile=..\assets\icons\app.ico
[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
[Tasks]
Name: "startup"; Description: "Start AirSnip OCR when I sign in"; Flags: unchecked
Name: "desktop"; Description: "Create a desktop shortcut"
[Files]
Source: "..\dist\AirSnip-OCR\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion
[Icons]
Name: "{userprograms}\AirSnip OCR\AirSnip OCR"; Filename: "{app}\AirSnip-OCR.exe"
Name: "{userprograms}\AirSnip OCR\Download models"; Filename: "{app}\Models.cmd"; WorkingDir: "{app}"
Name: "{userdesktop}\AirSnip OCR"; Filename: "{app}\AirSnip-OCR.exe"; Tasks: desktop
[Run]
Filename: "{app}\AirSnip-OCR.exe"; Parameters: "--enable-autostart"; Tasks: startup; Flags: runhidden waituntilterminated
Filename: "{app}\Models.cmd"; Description: "Download optional models"; Flags: postinstall shellexec skipifsilent unchecked
Filename: "{app}\AirSnip-OCR.exe"; Description: "Launch AirSnip OCR"; Flags: postinstall nowait skipifsilent
[UninstallRun]
Filename: "{app}\AirSnip-OCR.exe"; Parameters: "--remove-autostart"; Flags: runhidden waituntilterminated skipifdoesntexist
