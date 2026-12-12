!include LogicLib.nsh

!macro NSIS_HOOK_PREINSTALL
  Call EnsureBundledGitWritable
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${IfNot} ${FileExists} "$INSTDIR\mingit\cmd\git.exe"
    MessageBox MB_ICONSTOP "安装包里没有带上 Git。请重新下载安装包。"
    Abort
  ${EndIf}
!macroend

Function EnsureBundledGitWritable
  StrCpy $R9 $INSTDIR 1 -1
  ${If} $R9 == "\"
    StrCpy $INSTDIR $INSTDIR -1
  ${EndIf}
  CreateDirectory "$INSTDIR\mingit"
  ClearErrors
  FileOpen $R9 "$INSTDIR\mingit\write.probe" w
  ${IfNot} ${Errors}
    FileClose $R9
    Delete "$INSTDIR\mingit\write.probe"
    Delete "$TEMP\odgit-git-elevate"
    Return
  ${EndIf}
  ${If} ${FileExists} "$TEMP\odgit-git-elevate"
    Delete "$TEMP\odgit-git-elevate"
    MessageBox MB_ICONSTOP "这个位置无法写入 Git。请改成当前用户的文件夹。"
    Abort
  ${EndIf}
  System::Call 'shell32::IsUserAnAdmin()i.r0'
  ${If} $0 = 0
    MessageBox MB_ICONINFORMATION "这个位置需要管理员权限才能装上 Git。"
    FileOpen $R8 "$TEMP\odgit-git-elevate" w
    FileClose $R8
    ExecShell "runas" "$EXEPATH" "/D=$INSTDIR"
    ${IfNot} ${Errors}
      SetErrorLevel 0
      Quit
    ${EndIf}
    Delete "$TEMP\odgit-git-elevate"
    MessageBox MB_ICONSTOP "要把 Git 装到这个位置，需要管理员权限。"
    Abort
  ${EndIf}
  MessageBox MB_ICONSTOP "这个位置无法写入 Git。请改成当前用户的文件夹。"
  Abort
FunctionEnd
