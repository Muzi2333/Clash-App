; Tauri NSIS 安装器钩子：覆盖安装时刷新桌面 / 开始菜单快捷方式图标。
;
; 背景：Tauri 模板在 `$UpdateMode = 1` 或旧快捷方式已存在时跳过
; CreateOrUpdate*Shortcut，快捷方式图标缓存停留在旧图标。这里在安装完成后
; 重建快捷方式（指向新 exe 的图标），并通知 Shell 逐项刷新图标缓存。
;
; 注意：钩子文件在模板定义 `${PRODUCTNAME}` / `${MAINBINARYNAME}` 之前被 include，
; 所以这些宏只能在宏体内（展开时）使用，不能写在钩子顶层或函数外。

!include "LogicLib.nsh"
!include "StrFunc.nsh"
${StrStr}

!macro NSIS_HOOK_PREINSTALL
!macroend

; PREFINISHPAGE 展开在 MUI_PAGE_FINISH 定义处（页面定义阶段，非 Section 上下文），
; 不能放 Call；真正的刷新统一在 POSTINSTALL（Section Install 末尾）执行。
!macro NSIS_HOOK_PREFINISHPAGE
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; 覆盖安装时桌面快捷方式只会在完成页勾选时才创建；这里先保证它存在并指向新 exe。
  Call EnsureClashDesktopShortcut
  Call RefreshClashShortcuts
  SetAutoClose true
!macroend

!macro NSIS_HOOK_PREUNINSTALL
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend

; 递归刷新一个目录（及其一级子目录）里的 Clash 快捷方式，覆盖用户可能手动
; 创建/放置到桌面子文件夹的入口；同时清理旧产品名（Clash Manager）遗留快捷方式。
Function EnsureClashDesktopShortcut
  ; 覆盖安装时模板只会在完成页勾选时才创建桌面快捷方式；缺失时先补建，
  ; 已有则不动（保留用户自定义名称/位置），图标始终来自目标 exe。
  ${IfNot} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
    CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !ifmacrodef SetLnkAppUserModelId
    !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
    !endif
    System::Call 'shell32::SHChangeNotify(i, i, w, i) (0x2000, 0x1005, "$DESKTOP\${PRODUCTNAME}.lnk", 0)'
    DetailPrint "Created shortcut: $DESKTOP\${PRODUCTNAME}.lnk"
  ${EndIf}
FunctionEnd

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
