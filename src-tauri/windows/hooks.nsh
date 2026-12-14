; Tauri NSIS installer hooks.
; The app adds its context-menu entries under HKCU at runtime; remove them on uninstall.
; Keep this list in sync with VIDEO_EXTS in src-tauri/src/context_menu.rs.

!macro TOMP3_DEL_MENU EXT
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.${EXT}\shell\toMP3"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro TOMP3_DEL_MENU "mp4"
  !insertmacro TOMP3_DEL_MENU "m4v"
  !insertmacro TOMP3_DEL_MENU "mkv"
  !insertmacro TOMP3_DEL_MENU "webm"
  !insertmacro TOMP3_DEL_MENU "mov"
  !insertmacro TOMP3_DEL_MENU "avi"
  !insertmacro TOMP3_DEL_MENU "flv"
  !insertmacro TOMP3_DEL_MENU "f4v"
  !insertmacro TOMP3_DEL_MENU "wmv"
  !insertmacro TOMP3_DEL_MENU "asf"
  !insertmacro TOMP3_DEL_MENU "ts"
  !insertmacro TOMP3_DEL_MENU "m2ts"
  !insertmacro TOMP3_DEL_MENU "mts"
  !insertmacro TOMP3_DEL_MENU "mpg"
  !insertmacro TOMP3_DEL_MENU "mpeg"
  !insertmacro TOMP3_DEL_MENU "vob"
  !insertmacro TOMP3_DEL_MENU "3gp"
  !insertmacro TOMP3_DEL_MENU "3g2"
  !insertmacro TOMP3_DEL_MENU "rm"
  !insertmacro TOMP3_DEL_MENU "rmvb"
  !insertmacro TOMP3_DEL_MENU "ogv"
  !insertmacro TOMP3_DEL_MENU "mxf"
  !insertmacro TOMP3_DEL_MENU "dv"
  !insertmacro TOMP3_DEL_MENU "wtv"
!macroend
