Unicode true
!include "MUI2.nsh"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Folio"
!define MUI_ICON "..\..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\..\src-tauri\icons\icon.ico"
Name "Folio"
OutFile "..\..\Folio_${VERSION}_x64-setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Folio"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Folio.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"
Function .onInit
  IfSilent done
  !insertmacro MUI_LANGDLL_DISPLAY
done:
FunctionEnd
Section
  SetOutPath "$INSTDIR"
  File /oname=Folio.exe "target\release\folio-gpui.exe"
  CreateDirectory "$INSTDIR\cache\thumbnails"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortCut "$DESKTOP\Folio.lnk" "$INSTDIR\Folio.exe"
  CreateShortCut "$SMPROGRAMS\Folio.lnk" "$INSTDIR\Folio.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Folio"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\Folio.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  DeleteRegKey HKCU "Software\Classes\.folio"
  WriteRegStr HKCU "Software\Classes\.fol" "" "Folio.Board"
  WriteRegStr HKCU "Software\Classes\Folio.Board" "" "Folio 画布文件"
  WriteRegStr HKCU "Software\Classes\Folio.Board\DefaultIcon" "" "$INSTDIR\Folio.exe,0"
  WriteRegStr HKCU "Software\Classes\Folio.Board\shell\open\command" "" '"$INSTDIR\Folio.exe" "%1"'
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ; The installer is 32-bit even on x64. Avoid WOW64 redirection.
  IfFileExists "$WINDIR\Sysnative\ie4uinit.exe" 0 +3
    nsExec::Exec /TIMEOUT=5000 '"$WINDIR\Sysnative\ie4uinit.exe" -show'
    Goto +2
  nsExec::Exec /TIMEOUT=5000 '"$SYSDIR\ie4uinit.exe" -show'
  Pop $0
SectionEnd
Section "Uninstall"
  Delete "$DESKTOP\Folio.lnk"
  Delete "$SMPROGRAMS\Folio.lnk"
  Delete "$INSTDIR\Folio.exe"
  Delete "$INSTDIR\uninstall.exe"
  DeleteRegKey HKCU "${KEY}"
  DeleteRegKey HKCU "Software\Classes\.folio"
  DeleteRegKey HKCU "Software\Classes\.fol"
  DeleteRegKey HKCU "Software\Classes\Folio.Board"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  RMDir "$INSTDIR"
SectionEnd
