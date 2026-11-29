; NodeTalk installer hooks (T-1202): Windows Firewall rules so peers on
; the LAN can find and reach NodeTalk without the first-run prompt.
; - "NodeTalk": the program, any port (TCP chat/files use a free port by
;   default, and the UDP discovery sockets too);
; - "NodeTalk discovery": UDP 45821 (broadcast) and 45822 (multicast).
; Both only on private and domain networks, never on public ones.
; Adding rules needs administrator rights: a per-user install skips them
; quietly and Windows asks on first use instead. Rules are replaced on
; every install (updates) and removed on uninstall.

!macro NodeTalkRemoveFirewallRules
  nsExec::Exec 'netsh advfirewall firewall delete rule name="NodeTalk"'
  Pop $0
  nsExec::Exec 'netsh advfirewall firewall delete rule name="NodeTalk discovery"'
  Pop $0
!macroend

;
; NodeTalk 0.1.x (Inno Setup) installed into the same folder by default:
; 1.0 over it left two entries in Apps, and uninstalling 0.1.x then
; deleted the 1.0 executable (T-1305). Remove 0.1.x silently first; its
; uninstaller keeps the user data that 1.0 imports. The Inno uninstaller
; re-launches itself from a temp copy, so wait for its registry entry to go.
!define NODETALK_LEGACY_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\{CC4D6F62-1B4A-4D3F-9A0B-9E8F9F0B3E10}_is1"

!macro NodeTalkRemoveLegacyFrom ROOT
  ReadRegStr $R0 ${ROOT} "${NODETALK_LEGACY_KEY}" "UninstallString"
  StrCmp $R0 "" nodetalk_legacy_done_${ROOT}
  DetailPrint "Removing NodeTalk 0.1.x (your data stays and is imported)"
  ExecWait '$R0 /VERYSILENT /SUPPRESSMSGBOXES /NORESTART' $R1
  StrCpy $R2 0
  nodetalk_legacy_wait_${ROOT}:
    ReadRegStr $R0 ${ROOT} "${NODETALK_LEGACY_KEY}" "UninstallString"
    StrCmp $R0 "" nodetalk_legacy_gone_${ROOT}
    IntOp $R2 $R2 + 1
    ; Up to 60 s.
    IntCmp $R2 120 nodetalk_legacy_gone_${ROOT}
    Sleep 500
    Goto nodetalk_legacy_wait_${ROOT}
  nodetalk_legacy_gone_${ROOT}:
  ; The uninstaller's temp copy may still hold files for a moment.
  Sleep 1000
  nodetalk_legacy_done_${ROOT}:
!macroend

!macro NSIS_HOOK_PREINSTALL
  Push $R0
  Push $R1
  Push $R2
  SetRegView 64
  !insertmacro NodeTalkRemoveLegacyFrom HKLM
  !insertmacro NodeTalkRemoveLegacyFrom HKCU
  Pop $R2
  Pop $R1
  Pop $R0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro NodeTalkRemoveFirewallRules
  nsExec::Exec 'netsh advfirewall firewall add rule name="NodeTalk" dir=in action=allow program="$INSTDIR\nodetalk.exe" enable=yes profile=private,domain'
  Pop $0
  nsExec::Exec 'netsh advfirewall firewall add rule name="NodeTalk discovery" dir=in action=allow protocol=UDP localport=45821-45822 enable=yes profile=private,domain'
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro NodeTalkRemoveFirewallRules
!macroend
