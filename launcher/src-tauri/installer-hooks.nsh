; The launcher's elevated helper tasks (fan, stats, MSI repair) point at the installed exe:
; the launcher registers them itself (src-tauri/src/tasks.rs). The installer runs elevated (perMachine).
!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\claw-launcher.exe" --register-tasks'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /TN ClawLauncherFan /F'
  nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /TN ClawLauncherStats /F'
  nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /TN ClawLauncherMsiRepair /F'
  nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /TN ClawLauncherBattery /F'
!macroend
