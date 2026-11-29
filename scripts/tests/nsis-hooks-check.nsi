; Compiles the installer hooks outside the Tauri bundle (CI, T-1202):
; a syntax error would otherwise only show in the Windows release build.
Unicode true
OutFile "nsis-hooks-check.exe"
RequestExecutionLevel user
InstallDir "$TEMP\NodeTalkHooksCheck"
!include "../../src-tauri/windows/hooks.nsh"

Section "install"
  !insertmacro NSIS_HOOK_PREINSTALL
  !insertmacro NSIS_HOOK_POSTINSTALL
SectionEnd

Section "un.uninstall"
  !insertmacro NSIS_HOOK_PREUNINSTALL
SectionEnd
