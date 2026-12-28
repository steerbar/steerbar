; Lo que el instalador de Tauri no sabe de Steerbar.

; Al quitarla de verdad se desconecta de Claude y de ChatGPT: si no, seguirían llamando a un programa
; que ya no está. Cuando es el instalador quien la quita para poner otra versión, no: el desinstalador
; se ejecuta entonces desde su carpeta, y no desde una copia temporal.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} $PassiveMode <> 1
  ${AndIf} $EXEDIR != $INSTDIR
    ExecWait '"$INSTDIR\Steerbar.exe" --quitar'
  ${EndIf}
!macroend

; La versión anterior la guarda Steerbar al actualizarse. Sus ajustes solo se borran si se pide.
!macro NSIS_HOOK_POSTUNINSTALL
  RMDir /r "$INSTDIR\version-anterior"
  RMDir "$INSTDIR"
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir /r "$PROFILE\.steerbar"
  ${EndIf}
!macroend
