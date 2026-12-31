; Tauri NSIS 安装器钩子：覆盖安装时刷新桌面 / 开始菜单快捷方式图标。
;
; 背景：Tauri 模板覆盖安装时可能跳过快捷方式重建。这里只更新已有快捷方式图标，
; 不创建新桌面文件或快捷方式，并通知 Shell 逐项刷新图标缓存。
;
; 注意：钩子文件在模板定义 `${PRODUCTNAME}` / `${MAINBINARYNAME}` 之前被 include，
; 所以这些宏只能在宏体内（展开时）使用，不能写在钩子顶层或函数外。

!include "LogicLib.nsh"
!include "StrFunc.nsh"
${StrStr}

!macro NSIS_HOOK_PREINSTALL
  ; 复制文件前先处理正在运行的 Clash：C（程序优雅退出）→ B（用户确认后强制退出）→ A（提示手动处理）。
  ; 直接展开在 Section 内，位于模板内置 CheckIfAppIsRunning 之前；全部失败时会 Abort 中止安装。
  !insertmacro ClashStopRunningAppBody
!macroend

; PREFINISHPAGE 展开在 MUI_PAGE_FINISH 定义处（页面定义阶段，非 Section 上下文），
; 不能放 Call；真正的刷新统一在 POSTINSTALL（Section Install 末尾）执行。
!macro NSIS_HOOK_PREFINISHPAGE
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; 只刷新已存在的快捷方式；不要在覆盖安装时补建桌面快捷方式，避免改变用户选择。
  Call RefreshClashShortcuts
  SetAutoClose true
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; 卸载删除文件前同样走 C → B → A，避免“权限不足，无法关闭 Clash”直接中止卸载。
  !insertmacro ClashStopRunningAppBody
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend

; ---------------------------------------------------------------------------
; 安装/卸载前安全关闭 Clash（C → B → A）
;
; clash.exe 以管理员运行（requireAdministrator），旧模板用 Restart Manager 以普通权限
; 调用会直接被拒绝。这里改为调用项目自带的子命令（安装器模板已 RequestExecutionLevel admin）：
;   --clash-installer-stop=graceful  通过命名事件请求实例关闭代理/TUN 并优雅退出（约 9 秒）
;   --clash-installer-stop=force     优雅失败后按安装目录精确结束 clash.exe / clash-core.exe / 托管内核
; 全部失败后中止安装并提示手动处理，绝不在文件仍被占用时继续覆盖。
; ---------------------------------------------------------------------------
!macro ClashCheckWritableFile FILEPATH LABEL
  ${If} ${FileExists} `${FILEPATH}`
    ClearErrors
    ; append 模式只探测写权限，不会截断或改写原文件
    FileOpen $R0 `${FILEPATH}` a
    IfErrors ${LABEL}_busy
    FileClose $R0
  ${EndIf}
  Goto ${LABEL}_done
${LABEL}_busy:
  StrCpy $1 1
${LABEL}_done:
!macroend

; 等待主程序与 sidecar 文件句柄真正释放。Tauri 更新器 kill() 不等待进程退出，
; 安装器前置进程检测可能刚好错过正在退出的 clash-core.exe，导致解压覆盖时报
; “无法打开要写入的文件 ...\clash-core.exe”。这里显式探测写权限并补一次强杀。
; 返回：$0 = 0 可写，1 = 仍被占用。
Function ClashWaitForFilesUnlocked
  Push $0
  Push $1
  Push $2
  Push $3
  Push $R0
  StrCpy $3 0
  ClashUnlockLoop:
    StrCpy $1 0
    !insertmacro ClashCheckWritableFile "$INSTDIR\clash.exe" ClashUnlockShell
    !insertmacro ClashCheckWritableFile "$INSTDIR\clash-core.exe" ClashUnlockCore
    StrCmp $1 0 ClashUnlockOk
    IntCmp $3 20 ClashUnlockFailed ClashUnlockRetry ClashUnlockRetry
  ClashUnlockRetry:
    IntCmp $3 0 ClashUnlockForceFirst ClashUnlockCheckSecond ClashUnlockCheckSecond
  ClashUnlockForceFirst:
    nsExec::ExecToStack '"$INSTDIR\clash.exe" --clash-installer-stop=force'
    Pop $0
    Pop $1
    Goto ClashUnlockSleep
  ClashUnlockCheckSecond:
    IntCmp $3 10 ClashUnlockForceSecond ClashUnlockSleep ClashUnlockSleep
  ClashUnlockForceSecond:
    nsExec::ExecToStack '"$INSTDIR\clash.exe" --clash-installer-stop=force'
    Pop $0
    Pop $1
  ClashUnlockSleep:
    System::Call 'kernel32::Sleep(i 200)'
    IntOp $3 $3 + 1
    Goto ClashUnlockLoop
  ClashUnlockOk:
    StrCpy $0 0
    Goto ClashUnlockDone
  ClashUnlockFailed:
    StrCpy $0 1
  ClashUnlockDone:
  Pop $R0
  Pop $3
  Pop $2
  Pop $1
FunctionEnd

!macro ClashStopRunningAppBody
  Push $0
  Push $1

  IfFileExists "$INSTDIR\clash.exe" 0 clash_stop_done

  ; C：先尝试让程序优雅退出（关闭系统代理、释放 TUN、停止内核与 sidecar）。
  nsExec::ExecToStack '"$INSTDIR\clash.exe" --clash-installer-stop=graceful'
  Pop $0 ; return value
  Pop $1 ; output
  StrCmp $0 "0" clash_stop_unlock

  ; 静默 (/S) 或被动 (/P) 安装不能等待用户点按钮：直接进入强制退出。
  IfSilent clash_stop_force
  StrCmp $PassiveMode "1" clash_stop_force

  ; B：优雅退出超时或失败，明确询问用户是否强制退出并继续。
  MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "Clash 正在运行$\r$\n$\r$\n安装/卸载程序需要先退出 Clash 才能继续，避免覆盖失败或重复启动。$\r$\n程序会先关闭系统代理与 TUN，再安全退出 Clash。$\r$\n$\r$\n点击「确定」：退出 Clash 并继续。若 Clash 未响应，将强制结束进程（可能导致未保存的更改丢失）。$\r$\n点击「取消」：中止安装或卸载，不对现有文件做任何修改。" IDOK clash_stop_force IDCANCEL clash_stop_cancel

  clash_stop_force:
    nsExec::ExecToStack '"$INSTDIR\clash.exe" --clash-installer-stop=force'
    Pop $0
    Pop $1
    StrCmp $0 "0" clash_stop_unlock

    ; A：仍无法关闭（权限不足或进程无响应），给出明确的手动处理指引并中止。
    MessageBox MB_OK|MB_ICONSTOP "无法关闭正在运行的 Clash（权限不足或进程无响应）。$\r$\n$\r$\n请在任务管理器中结束 clash.exe 和 clash-core.exe，或重启电脑后再重试。$\r$\n安装/卸载已中止，未修改任何文件。"
    Abort

  clash_stop_cancel:
    Abort

  clash_stop_unlock:
    Call ClashWaitForFilesUnlocked
    StrCmp $0 "0" clash_stop_done
    MessageBox MB_OK|MB_ICONSTOP "Clash 程序文件仍被占用，无法完成安装/卸载。$\r$\n$\r$\n请在任务管理器中结束 clash.exe 和 clash-core.exe，或重启电脑后再重试。$\r$\n安装/卸载已中止，未修改任何文件。"
    Abort

  clash_stop_done:
  Pop $1
  Pop $0
!macroend

; 递归刷新一个目录（及其一级子目录）里的 Clash 快捷方式；不创建或删除快捷方式。
Function RefreshClashDir
  ; $0 = 目录路径；函数入口先保护本层状态（递归调用会占用 $0-$5 工作寄存器）。
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  Push $6

  FindFirst $1 $2 "$0\*.lnk"
  Loop:
    StrCmp $2 "" Done
    ; 只处理文件名包含 Clash 的快捷方式（大小写不敏感由 FindFirst 在 Windows 处理）
    ${StrStr} $3 $2 "Clash"
    StrCmp $3 "" Next
    StrCpy $4 "$0\$2"
    ${If} ${FileExists} "$4"
      Delete "$4"
      CreateShortcut "$4" "$5"
      !ifmacrodef SetLnkAppUserModelId
      !insertmacro SetLnkAppUserModelId "$4"
      !endif
      System::Call 'shell32::SHChangeNotify(i, i, w, i) (0x2000, 0x1005, "$4", 0)'
      DetailPrint "Refreshed shortcut: $4"
    ${EndIf}
  Next:
    FindNext $1 $2
    Goto Loop
  Done:
  FindClose $1

  ; 递归一级子目录（桌面常见分类文件夹）
  FindFirst $1 $2 "$0\*.*"
  LoopDir:
    StrCmp $2 "" DoneDir
    StrCmp $2 "." NextDir
    StrCmp $2 ".." NextDir
    ${If} ${FileExists} "$0\$2\*.*"
      Push $0
      StrCpy $0 "$0\$2"
      Call RefreshClashDir
      Pop $0
    ${ElseIf} ${FileExists} "$0\$2\*"
      ; FindFirst 在「无子目录但目录内有文件」时仍可能匹配，跳过即可
    ${EndIf}
  NextDir:
    FindNext $1 $2
    Goto LoopDir
  DoneDir:
  FindClose $1

  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

Function RefreshClashShortcuts
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5

  StrCpy $5 "$INSTDIR\${MAINBINARYNAME}.exe"

  ; 当前用户桌面与公共桌面（含一级子目录）
  StrCpy $0 "$DESKTOP"
  Call RefreshClashDir
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders" "Common Desktop"
  ${If} $0 != ""
    Call RefreshClashDir
  ${EndIf}

  ; 开始菜单：用户/公共 Programs 根目录（含一级子目录）
  StrCpy $0 "$SMPROGRAMS"
  Call RefreshClashDir
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders" "Common Programs"
  ${If} $0 != ""
    Call RefreshClashDir
  ${EndIf}

  ; 通知 Shell 重新读取图标缓存
  System::Call 'shell32::SHChangeNotify(i, i, w, i) (0x08000000, 0x1000, 0, 0)'

  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd
