; Inno Setup script of the Windows installer of VANADIUM NC.
;   iscc /DVersion=0.1.3 /DSrc=..\..\target\release packaging\windows\vanadium-nc.iss
; Installed for the user, no administrator rights: %LOCALAPPDATA%\Programs\VANADIUM NC.
; The folder stays writable by the user, so the in-app UPDATE keeps working.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Src
  #define Src "..\..\target\release"
#endif

[Setup]
; fixed: Windows recognizes the same program across versions (upgrade in place, one uninstall entry)
AppId={{6F3C2A1E-8B7D-4E5F-9A0B-1C2D3E4F5A6B}
AppName=VANADIUM NC
AppVersion={#Version}
AppVerName=VANADIUM NC {#Version}
AppPublisher=VANADIUM NC
AppPublisherURL=https://github.com/Remustgx/Vanadium-nc
AppSupportURL=https://github.com/Remustgx/Vanadium-nc/issues
DefaultDirName={localappdata}\Programs\VANADIUM NC
DefaultGroupName=VANADIUM NC
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=.
OutputBaseFilename=vanadium-nc-{#Version}-windows-x86_64-setup
SetupIconFile=vanadium-nc.ico
UninstallDisplayIcon={app}\vanadium-nc.exe
UninstallDisplayName=VANADIUM NC
LicenseFile=..\..\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; a running VANADIUM NC is closed before the files are replaced
CloseApplications=yes

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Src}\vanadium-nc.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\INSTALL-windows.txt"; DestDir: "{app}"; DestName: "INSTALL.txt"; Flags: ignoreversion
Source: "vanadium-nc.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\VANADIUM NC"; Filename: "{app}\vanadium-nc.exe"; IconFilename: "{app}\vanadium-nc.ico"
Name: "{group}\{cm:UninstallProgram,VANADIUM NC}"; Filename: "{uninstallexe}"
Name: "{userdesktop}\VANADIUM NC"; Filename: "{app}\vanadium-nc.exe"; IconFilename: "{app}\vanadium-nc.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\vanadium-nc.exe"; Description: "{cm:LaunchProgram,VANADIUM NC}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; left by the in-app update (the old program renamed while it was running)
Type: files; Name: "{app}\vanadium-nc.old.exe"
; settings, tool table and shop data (%USERPROFILE%\.config\grbl-sender) are kept
