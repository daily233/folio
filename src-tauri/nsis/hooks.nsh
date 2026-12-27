!macro NSIS_HOOK_POSTINSTALL
  System::Call 'shell32.dll::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  Push $0
  IfFileExists "$WINDIR\Sysnative\ie4uinit.exe" 0 +3
    nsExec::Exec /TIMEOUT=5000 '"$WINDIR\Sysnative\ie4uinit.exe" -show'
    Goto +2
  nsExec::Exec /TIMEOUT=5000 '"$SYSDIR\ie4uinit.exe" -show'
  Pop $0
  Pop $0
!macroend
