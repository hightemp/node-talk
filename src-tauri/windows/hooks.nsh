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
