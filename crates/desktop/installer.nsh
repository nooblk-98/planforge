; The app was called PlanForge up to 0.15.1, and Windows sees another name as another app.
; So the installer closes the old one first, and removes it once the new one is in place.
; Chats and settings are in %APPDATA%\PlanForge, which the old uninstaller does not touch.
!define OLD_APP "Software\Microsoft\Windows\CurrentVersion\Uninstall\PlanForge"
Var OldUninstaller
Var OldFolder

!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $OldUninstaller HKCU "${OLD_APP}" "UninstallString"
  ${If} $OldUninstaller != ""
    ; Its path is stored in quotes.
    StrCpy $OldUninstaller $OldUninstaller -1 1
    ${GetParent} $OldUninstaller $OldFolder
    !insertmacro CheckIfAppIsRunning "$OldFolder\planforge-desktop.exe" "PlanForge"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $OldUninstaller != ""
  ${AndIf} $OldFolder != $INSTDIR
  ${AndIf} ${FileExists} "$OldUninstaller"
    ${If} ${FileExists} "$DESKTOP\PlanForge.lnk"
      Call CreateOrUpdateDesktopShortcut
    ${EndIf}
    ; With _? the uninstaller runs from its own folder, so this waits for it to end.
    ExecWait '"$OldUninstaller" /S _?=$OldFolder'
    Delete "$OldUninstaller"
    RMDir "$OldFolder"
  ${EndIf}
!macroend
