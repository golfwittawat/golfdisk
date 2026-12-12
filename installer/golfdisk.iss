; GolfDisk installer (Inno Setup 6). Per-user, no admin rights.
; Build: ISCC.exe /DAppVersion=0.1.0 installer\golfdisk.iss  (or scripts\package.ps1)
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{7B1C2E64-5A0D-4F3B-9C1E-47A0D1F6B2A9}
AppName=GolfDisk
AppVersion={#AppVersion}
AppPublisher=golfwittawat
AppPublisherURL=https://github.com/golfwittawat/golfdisk
AppSupportURL=https://github.com/golfwittawat/golfdisk/issues
AppUpdatesURL=https://github.com/golfwittawat/golfdisk/releases
DefaultDirName={autopf}\GolfDisk
DefaultGroupName=GolfDisk
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=GolfDisk-Setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayName=GolfDisk
UninstallDisplayIcon={app}\GolfDisk.exe
VersionInfoVersion={#AppVersion}

[Languages]
Name: "thai"; MessagesFile: "compiler:Languages\Thai.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
thai.AskRemoveData=ต้องการลบการตั้งค่าและบันทึกการทำงานของ GolfDisk ที่ %APPDATA%\GolfDisk ด้วยหรือไม่?
english.AskRemoveData=Also delete GolfDisk settings and logs in %APPDATA%\GolfDisk?
thai.DesktopIcon=สร้างไอคอนบนเดสก์ท็อป
english.DesktopIcon=Create a desktop icon

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; Flags: unchecked

[Files]
Source: "..\dist\stage\GolfDisk.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\stage\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\stage\user-guide.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\stage\screens\guide\*"; DestDir: "{app}\screens\guide"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\dist\stage\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{group}\GolfDisk"; Filename: "{app}\GolfDisk.exe"
Name: "{group}\{cm:UninstallProgram,GolfDisk}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\GolfDisk"; Filename: "{app}\GolfDisk.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\GolfDisk.exe"; Description: "{cm:LaunchProgram,GolfDisk}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    DataDir := ExpandConstant('{userappdata}\GolfDisk');
    if DirExists(DataDir) and (not UninstallSilent) then
      if MsgBox(ExpandConstant('{cm:AskRemoveData}'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(DataDir, True, True, True);
  end;
end;
