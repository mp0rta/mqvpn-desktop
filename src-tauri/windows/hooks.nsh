; Sets $0 to the exit code of service.ps1, or to 0 when the engine (and the script) is not bundled.
!macro MQVPN_SERVICE verb
  ${If} ${FileExists} "$INSTDIR\engine\service.ps1"
    ; Sysnative: the 32-bit installer runs the 64-bit PowerShell
    nsExec::ExecToLog '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\engine\service.ps1" ${verb}'
    Pop $0
  ${Else}
    StrCpy $0 0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; the template's own check, done first so that cancelling it leaves the service running
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro MQVPN_SERVICE stop
  ${If} $0 != 0
    Abort "Could not stop the mqvpn service."
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro MQVPN_SERVICE install
  ${If} $0 != 0
    Abort "Could not start the mqvpn service. See the installer log."
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro MQVPN_SERVICE uninstall
  ${If} $0 != 0
    Abort "Could not remove the mqvpn service."
  ${EndIf}
!macroend
