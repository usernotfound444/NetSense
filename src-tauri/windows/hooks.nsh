!macro NSIS_HOOK_PREUNINSTALL
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "NetSense.dev.chandan.netsense"
  StrCmp $0 '$\"$INSTDIR\netsense.exe$\" --startup' 0 +2
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "NetSense.dev.chandan.netsense"
!macroend
