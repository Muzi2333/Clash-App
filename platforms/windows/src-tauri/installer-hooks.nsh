; Tauri NSIS 安装器钩子：覆盖安装时刷新 / 修复本程序自己的快捷方式图标，
; 并在安装 / 卸载前安全关闭正在运行的 Clash。
;
; 背景：Tauri 模板在 /UPDATE 等模式下会跳过快捷方式重建。这里只处理目标程序确实
; 指向本程序的快捷方式（桌面、公共桌面、开始菜单，含子目录），不按文件名猜测、
; 不创建新快捷方式，并通知 Shell 逐项刷新图标缓存。
;
; 注意：钩子文件在模板定义 `${PRODUCTNAME}` / `${MAINBINARYNAME}` 之前被 include。
; 因此这些宏只能在【宏体】内使用（展开时已定义），不能写在钩子顶层或 Function 内：
; 函数体在 include 时即被解析，未定义的 ${...} 会被 NSIS 当成字面量保留（历史 bug：
; 快捷方式目标被写成 `$INSTDIR\${MAINBINARYNAME}.exe`）。
; 需要主程序路径这类值，统一由 NSIS_HOOK_POSTINSTALL 在展开时写入全局变量。

!include "LogicLib.nsh"
!include "Win\COM.nsh"

!define /ifndef CLASH_MAX_PATH 260
!define /ifndef CLASH_SLGP_RAWPATH 0x4

; 以下变量由 NSIS_HOOK_POSTINSTALL 在宏展开时赋值（见下）
Var ClashExeTarget        ; 本次安装的主程序完整路径：$INSTDIR\${MAINBINARYNAME}.exe
Var ClashOldExeTarget     ; 旧版主程序路径（模板记录的历史 MAINBINARYNAME），无则为空
Var ClashBrokenExeTarget  ; 历史 bug 写死在快捷方式里的字面量目标
Var ClashProductLinkName  ; 本程序标准快捷方式文件名：${PRODUCTNAME}.lnk

!macro NSIS_HOOK_PREINSTALL
  ; 复制文件前先处理正在运行的 Clash：C（程序优雅退出）→ B（用户确认后强制退出）→ A（提示手动处理）。
  ; 直接展开在 Section 内，位于模板内置 CheckIfAppIsRunning 之前；全部失败时会 Abort 中止安装。
  !insertmacro ClashStopRunningAppBody Install
!macroend

; PREFINISHPAGE 展开在 MUI_PAGE_FINISH 定义处（页面定义阶段，非 Section 上下文），
; 不能放 Call；真正的刷新统一在 POSTINSTALL（Section Install 末尾）执行。
!macro NSIS_HOOK_PREFINISHPAGE
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; 在这里（宏体内）展开模板宏，让 ${MAINBINARYNAME} / ${PRODUCTNAME} 得到真实值。
  StrCpy $ClashExeTarget "$INSTDIR\${MAINBINARYNAME}.exe"
  ; 历史 bug 写入的字面量目标：$INSTDIR\ + "${MAINBINARYNAME}.exe"；用运行时拼接触发字面量，
  ; 避免宏展开时 ${...} 被再次展开
  StrCpy $ClashBrokenExeTarget "$INSTDIR\$$"
  StrCpy $ClashBrokenExeTarget "$ClashBrokenExeTarget{MAINBINARYNAME}.exe"
  StrCpy $ClashProductLinkName "${PRODUCTNAME}.lnk"
  StrCpy $ClashOldExeTarget ""
  ${If} $OldMainBinaryName != ""
  ${AndIf} $OldMainBinaryName != "${MAINBINARYNAME}.exe"
    StrCpy $ClashOldExeTarget "$INSTDIR\$OldMainBinaryName"
  ${EndIf}
  ; 只刷新已存在的、属于本程序的快捷方式；不在覆盖安装时补建桌面快捷方式，避免改变用户选择。
  Call RefreshClashShortcuts
  SetAutoClose true
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; 卸载删除文件前同样走 C → B → A，避免“权限不足，无法关闭 Clash”直接中止卸载。
  !insertmacro ClashStopRunningAppBody Uninstall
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
; 宏体直接展开在 Section 内（卸载段不能用普通 Function 调用），用 PREFIX 隔离标签。
!macro ClashStopRunningAppBody PREFIX
  Push $0
  Push $1
  Push $2
  Push $3
  Push $R0

  IfFileExists "$INSTDIR\clash.exe" 0 ${PREFIX}_stop_done

  ; C：先尝试让程序优雅退出（关闭系统代理、释放 TUN、停止内核与 sidecar）。
  nsExec::ExecToStack '"$INSTDIR\clash.exe" --clash-installer-stop=graceful'
  Pop $0 ; return value
  Pop $1 ; output
  StrCmp $0 "0" ${PREFIX}_stop_unlock

  ; 静默 (/S) 或被动 (/P) 安装不能等待用户点按钮：直接进入强制退出。
  IfSilent ${PREFIX}_stop_force
  StrCmp $PassiveMode "1" ${PREFIX}_stop_force

  ; B：优雅退出超时或失败，明确询问用户是否强制退出并继续。
  MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "Clash 正在运行$\r$\n$\r$\n安装/卸载程序需要先退出 Clash 才能继续，避免覆盖失败或重复启动。$\r$\n程序会先关闭系统代理与 TUN，再安全退出 Clash。$\r$\n$\r$\n点击「确定」：退出 Clash 并继续。若 Clash 未响应，将强制结束进程（可能导致未保存的更改丢失）。$\r$\n点击「取消」：中止安装或卸载，不对现有文件做任何修改。" IDOK ${PREFIX}_stop_force IDCANCEL ${PREFIX}_stop_cancel

  ${PREFIX}_stop_force:
    nsExec::ExecToStack '"$INSTDIR\clash.exe" --clash-installer-stop=force'
    Pop $0
    Pop $1
    StrCmp $0 "0" ${PREFIX}_stop_unlock

    ; A：仍无法关闭（权限不足或进程无响应），给出明确的手动处理指引并中止。
    MessageBox MB_OK|MB_ICONSTOP "无法关闭正在运行的 Clash（权限不足或进程无响应）。$\r$\n$\r$\n请在任务管理器中结束 clash.exe 和 clash-core.exe，或重启电脑后再重试。$\r$\n安装/卸载已中止，未修改任何文件。"
    Abort

  ${PREFIX}_stop_cancel:
    Abort

  ${PREFIX}_stop_unlock:
    StrCpy $3 0
  ${PREFIX}_unlock_loop:
    StrCpy $1 0
    !insertmacro ClashCheckWritableFile "$INSTDIR\clash.exe" ${PREFIX}_Shell
    !insertmacro ClashCheckWritableFile "$INSTDIR\clash-core.exe" ${PREFIX}_Core
    StrCmp $1 0 ${PREFIX}_unlock_ok
    IntCmp $3 20 ${PREFIX}_unlock_failed ${PREFIX}_unlock_retry ${PREFIX}_unlock_retry
  ${PREFIX}_unlock_retry:
    IntCmp $3 0 ${PREFIX}_unlock_force_first ${PREFIX}_unlock_check_second ${PREFIX}_unlock_check_second
  ${PREFIX}_unlock_force_first:
    nsExec::ExecToStack '"$INSTDIR\clash.exe" --clash-installer-stop=force'
    Pop $0
    Pop $1
    Goto ${PREFIX}_unlock_sleep
  ${PREFIX}_unlock_check_second:
    IntCmp $3 10 ${PREFIX}_unlock_force_second ${PREFIX}_unlock_sleep ${PREFIX}_unlock_sleep
  ${PREFIX}_unlock_force_second:
    nsExec::ExecToStack '"$INSTDIR\clash.exe" --clash-installer-stop=force'
    Pop $0
    Pop $1
  ${PREFIX}_unlock_sleep:
    System::Call 'kernel32::Sleep(i 200)'
    IntOp $3 $3 + 1
    Goto ${PREFIX}_unlock_loop
  ${PREFIX}_unlock_failed:
    MessageBox MB_OK|MB_ICONSTOP "Clash 程序文件仍被占用，无法完成安装/卸载。$\r$\n$\r$\n请在任务管理器中结束 clash.exe 和 clash-core.exe，或重启电脑后再重试。$\r$\n安装/卸载已中止，未修改任何文件。"
    Abort
  ${PREFIX}_unlock_ok:
  ${PREFIX}_stop_done:
  Pop $R0
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend

; ---------------------------------------------------------------------------
; 快捷方式刷新 / 修复
;
; 规则（历史 bug 的两处教训）：
;   1) 只按「目标程序」判断归属，绝不按文件名包含 "Clash" 匹配——否则 FlClash.lnk 等
;      第三方快捷方式会被覆盖成本程序快捷方式；
;   2) 就地改写（IShellLink::SetPath / SetIconLocation + IPersistFile::Save），不删除重建，
;      保留快捷方式的参数、起始位置、热键、AppUserModelID 与任务栏固定关系；
;   3) 历史版本把快捷方式目标写成了字面量 "$INSTDIR\${MAINBINARYNAME}.exe"。这类坏目标
;      仅当文件名恰好是 Clash.lnk 时才修复；其他被误改的第三方快捷方式原始目标已丢失，
;      无法从 .lnk 恢复，保持原样不碰。
; ---------------------------------------------------------------------------

; 检查并原位刷新 / 修复单个 .lnk
; 输入：$R2 = .lnk 完整路径；$R5 = .lnk 文件名（仅文件名）
; 输出：$R4 = 1 已处理（属于本程序并已刷新/修复）；0 与本程序无关、未改动
; 说明：保留 $R2 / $R5 / $R4，其余用到的寄存器内部保存恢复。
Function ClashRefreshShortcutFile
  Push $0
  Push $1
  Push $2
  Push $3

  StrCpy $R4 0
  StrCpy $3 "" ; 新目标；为空表示不属于本程序

  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}", .r1)'
    ${If} $1 P<> 0
      Push $R2
      ${IPersistFile::Load} $1 '(s, ${STGM_READWRITE})'

      ; 读取快捷方式当前指向的目标程序（SLGP_RAWPATH 原样返回路径，不做展开/解析）
      ${IShellLink::GetPath} $0 '(.r2, ${CLASH_MAX_PATH}, 0, ${CLASH_SLGP_RAWPATH})'

      ; 归属判断 1：指向本程序当前主程序 → 仅刷新图标；指向旧版主程序名 → 迁移到当前主程序
      StrCmp $2 $ClashExeTarget 0 clash_try_old
        StrCpy $3 $ClashExeTarget
        Goto clash_owned
      clash_try_old:
      StrCmp $ClashOldExeTarget "" clash_try_broken
      StrCmp $2 $ClashOldExeTarget 0 clash_try_broken
        StrCpy $3 $ClashExeTarget
        Goto clash_owned
      clash_try_broken:
      ; 归属判断 2：历史 bug 写坏的字面量目标 → 只修本程序的标准快捷方式 Clash.lnk
      StrCmp $2 $ClashBrokenExeTarget 0 clash_done
      StrCmp $R5 $ClashProductLinkName 0 clash_done
        StrCpy $3 $ClashExeTarget

      clash_owned:
      ; 目标不同才改写路径；无论是否改写都重设图标位置并保存，促使 Shell 丢弃旧图标缓存
      StrCmp $3 $2 clash_set_icon
        Push $3
        ${IShellLink::SetPath} $0 '(s)'
      clash_set_icon:
      Push $ClashExeTarget
      ${IShellLink::SetIconLocation} $0 '(s, 0)'
      Push $R2
      ${IPersistFile::Save} $1 '(s, 1)'
      StrCpy $R4 1

      clash_done:
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}

  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; 遍历一个目录（及全部子目录）里的 .lnk；不创建、不删除任何文件。
; $0 = 目录路径（入口保存后在递归中复用）
Function RefreshClashDir
  Push $0
  Push $1
  Push $2

  FindFirst $1 $2 "$0\*.lnk"
  Loop:
    StrCmp $2 "" Done
    StrCpy $R2 "$0\$2"
    StrCpy $R5 $2
    Call ClashRefreshShortcutFile
    ${If} $R4 = 1
      System::Call 'shell32::SHChangeNotify(i, i, w, i) (0x2000, 0x1005, "$R2", 0)'
      DetailPrint "Refreshed shortcut: $R2"
    ${EndIf}
    FindNext $1 $2
    Goto Loop
  Done:
  FindClose $1

  ; 递归子目录（桌面 / 开始菜单里用户自建的分类文件夹）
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
    ${EndIf}
  NextDir:
    FindNext $1 $2
    Goto LoopDir
  DoneDir:
  FindClose $1

  Pop $2
  Pop $1
  Pop $0
FunctionEnd

Function RefreshClashShortcuts
  Push $0

  ; 当前用户桌面与公共桌面（含子目录）
  StrCpy $0 "$DESKTOP"
  Call RefreshClashDir
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders" "Common Desktop"
  ${If} $0 != ""
    Call RefreshClashDir
  ${EndIf}

  ; 开始菜单：用户 / 公共 Programs 根目录（含子目录）
  StrCpy $0 "$SMPROGRAMS"
  Call RefreshClashDir
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders" "Common Programs"
  ${If} $0 != ""
    Call RefreshClashDir
  ${EndIf}

  ; 通知 Shell 重新读取图标缓存
  System::Call 'shell32::SHChangeNotify(i, i, w, i) (0x08000000, 0x1000, 0, 0)'

  Pop $0
FunctionEnd
