; Sets $0 to the exit code of service.ps1, or to 0 when the engine (and the script) is not bundled.
!macro MQVPN_SERVICE verb
  ${If} ${FileExists} "$INSTDIR\engine\service.ps1"
    ; Sysnative exists only for a 32-bit process, which the installer is (Tauri's default installerTarget)
    nsExec::ExecToLog '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\engine\service.ps1" ${verb}'
    Pop $0
  ${Else}
    StrCpy $0 0
  ${EndIf}
!macroend

; Sets $0 to 1 when $INSTDIR is under `prefix`; == is case-insensitive.
!macro MQVPN_UNDER prefix
  StrLen $1 "${prefix}\"
  StrCpy $2 "$INSTDIR" $1
  ${If} $2 == "${prefix}\"
    StrCpy $0 1
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; refused here, before any file is copied; service.ps1 install checks it again
  StrCpy $0 0
  !insertmacro MQVPN_UNDER $PROGRAMFILES64
  !insertmacro MQVPN_UNDER $PROGRAMFILES32
  ${If} $0 == 0
    Abort "mqvpn must be installed under Program Files."
  ${EndIf}
  ; the template's own check, done before the stop so that cancelling it leaves the service running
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
