; Inno Setup script for RustyTI. Built by release.ps1:
;   ISCC.exe /DAppVersion=0.1.0 /DSourceExe=...\RustyTI.exe /DOutDir=...\releases installer\RustyTI.iss

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\..\target\release\rustyti.exe"
#endif
#ifndef OutDir
  #define OutDir "..\..\releases"
#endif

[Setup]
AppId={{5C6A1E5B-3D1F-4B8E-9A7C-2E4F6B8D0A13}
AppName=RustyTI
AppVersion={#AppVersion}
AppVerName=RustyTI {#AppVersion}
AppPublisher=RustyTI contributors
AppPublisherURL=https://github.com/ndirmn3/RustyTI
AppSupportURL=https://github.com/ndirmn3/RustyTI/issues
AppUpdatesURL=https://github.com/ndirmn3/RustyTI/releases
DefaultDirName={localappdata}\Programs\RustyTI
DisableDirPage=yes
DisableProgramGroupPage=yes
DefaultGroupName=RustyTI
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutDir}
OutputBaseFilename=RustyTI-Setup-x64
SetupIconFile=..\assets\rustyti.ico
UninstallDisplayIcon={app}\RustyTI.exe
UninstallDisplayName=RustyTI
LicenseFile=..\LICENSE
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
VersionInfoVersion={#AppVersion}
VersionInfoProductName=RustyTI

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "RustyTI.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\RustyTI"; Filename: "{app}\RustyTI.exe"
Name: "{userdesktop}\RustyTI"; Filename: "{app}\RustyTI.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\RustyTI.exe"; Parameters: "--bind-all"; Verb: "runas"; Flags: postinstall shellexec waituntilterminated skipifsilent; Check: NeedsDriver; Description: "Set up the USB driver for the connected calculator (Windows asks for permission)"
Filename: "{app}\RustyTI.exe"; Description: "{cm:LaunchProgram,RustyTI}"; Flags: postinstall nowait skipifsilent

[Code]
function NeedsDriver: Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{app}\RustyTI.exe'), '--needs-driver', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 1);
end;
