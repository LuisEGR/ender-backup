; Earlier versions bundled the server as photo-backup.exe; an upgrade leaves it behind.
!macro NSIS_HOOK_POSTINSTALL
  Delete "$INSTDIR\photo-backup.exe"
!macroend

