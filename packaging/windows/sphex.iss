#ifndef Executable
  #error Pass /DExecutable=<path to the Windows build of hex.exe>
#endif
#ifndef AppVersion
  #error Pass /DAppVersion=<version from Cargo.toml>
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif

[Setup]
AppId={{D93F8F70-7C69-48E0-9D09-CB65DB177259}
AppName=sphex
AppVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\sphex
PrivilegesRequired=lowest
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
DisableProgramGroupPage=yes
SetupIconFile=..\..\resources\windows\hex.ico
UninstallDisplayIcon={app}\hex.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename=sphex
MinVersion=10.0

[Files]
Source: "{#Executable}"; DestDir: "{app}"; DestName: "hex.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\sphex"; Filename: "{app}\hex.exe"; Parameters: "app"

[Run]
Filename: "{app}\hex.exe"; Parameters: "app"; Description: "Open sphex"; Flags: postinstall nowait skipifsilent
