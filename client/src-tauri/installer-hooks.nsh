!include LogicLib.nsh
!include nsDialogs.nsh

!define LANGUAGE_KOREAN 1042

; Whether only the MCP server is wanted, and the models to fetch, as their names for underscore-mcp.
Var IsHeadless
Var WantedModels
Var ViewerRadio
Var HeadlessRadio
Var FormulasBox
Var MeaningsBox
Var TranslationBox

; The strings of the template are declared after this file is read, so these are chosen here.
!macro Say VARIABLE KOREAN ENGLISH
  ${If} $LANGUAGE == ${LANGUAGE_KOREAN}
    StrCpy ${VARIABLE} "${KOREAN}"
  ${Else}
    StrCpy ${VARIABLE} "${ENGLISH}"
  ${EndIf}
!macroend

Page custom PageParts PageLeaveParts

Function PageParts
  ; An update without questions keeps what is installed.
  ${GetOptions} $CMDLINE "/P" $0
  ${IfNot} ${Errors}
    Abort
  ${EndIf}

  !insertmacro Say $1 "설치할 것" "What to install"
  !insertmacro Say $2 "나중에 설치 프로그램을 다시 실행해 바꿀 수 있습니다." "Run this installer again to change it later."
  !insertmacro MUI_HEADER_TEXT "$1" "$2"
  nsDialogs::Create 1018
  Pop $0

  !insertmacro Say $1 "전체: 논문을 읽는 뷰어와 AI 앱용 MCP 서버" "All: the viewer for papers and the MCP server for AI apps"
  ${NSD_CreateRadioButton} 0 4u 100% 12u "$1"
  Pop $ViewerRadio
  !insertmacro Say $1 "MCP 서버만: 서버의 상태와 로그를 보는 창만 있습니다" "Only the MCP server, with a window for its state and its log"
  ${NSD_CreateRadioButton} 0 20u 100% 12u "$1"
  Pop $HeadlessRadio
  ${If} $IsHeadless == ""
    ${If} ${FileExists} "$INSTDIR\headless"
      StrCpy $IsHeadless 1
    ${Else}
      StrCpy $IsHeadless 0
    ${EndIf}
  ${EndIf}
  ${If} $IsHeadless = 1
    ${NSD_Check} $HeadlessRadio
  ${Else}
    ${NSD_Check} $ViewerRadio
  ${EndIf}

  !insertmacro Say $1 "지금 받을 모델 (설정에서 나중에 받거나 지울 수 있습니다)" "Models to fetch now (the settings can fetch or remove them later)"
  ${NSD_CreateLabel} 0 48u 100% 10u "$1"
  Pop $0
  !insertmacro Say $1 "Semantic Search, 207 MB" "Semantic Search, 207 MB"
  ${NSD_CreateCheckbox} 0 62u 100% 12u "$1"
  Pop $MeaningsBox
  !insertmacro Say $1 "수식을 LaTeX 로 읽기, 308 MB, 상업적 용도로는 쓸 수 없음 (CC BY-NC-SA 4.0)" "Read formulas as LaTeX, 308 MB, not for commercial use (CC BY-NC-SA 4.0)"
  ${NSD_CreateCheckbox} 0 78u 100% 12u "$1"
  Pop $FormulasBox
  !insertmacro Say $1 "영어를 한국어로 번역하기, 1085 MB (뷰어에서만)" "Translate English into Korean, 1085 MB (in the viewer only)"
  ${NSD_CreateCheckbox} 0 94u 100% 12u "$1"
  Pop $TranslationBox
  nsDialogs::Show
FunctionEnd

Function PageLeaveParts
  ${NSD_GetState} $HeadlessRadio $IsHeadless
  StrCpy $WantedModels ""
  ${NSD_GetState} $MeaningsBox $0
  ${If} $0 = ${BST_CHECKED}
    StrCpy $WantedModels "$WantedModels meanings"
  ${EndIf}
  ${NSD_GetState} $FormulasBox $0
  ${If} $0 = ${BST_CHECKED}
    StrCpy $WantedModels "$WantedModels formulas"
  ${EndIf}
  ${NSD_GetState} $TranslationBox $0
  ${If} $0 = ${BST_CHECKED}
  ${AndIf} $IsHeadless = 0
    StrCpy $WantedModels "$WantedModels translation"
  ${EndIf}
FunctionEnd

; Sets $R9 to 1 when nothing is left in the place of a program.
!macro MoveAside FILE
  Delete "$INSTDIR\${FILE}.old"
  StrCpy $R9 1
  ${If} ${FileExists} "$INSTDIR\${FILE}"
    ClearErrors
    Rename "$INSTDIR\${FILE}" "$INSTDIR\${FILE}.old"
    ${If} ${Errors}
      StrCpy $R9 0
    ${EndIf}
  ${EndIf}
!macroend

!macro DeleteOld
  Delete "$INSTDIR\underscore-mcp.exe.old"
  Delete "$INSTDIR\${MAINBINARYNAME}.exe.old"
!macroend

; An AI app keeps the MCP server running, and Windows cannot replace or delete a running program.
; Tauri itself closes only the main program.
!macro NSIS_HOOK_PREINSTALL
  !insertmacro CheckIfAppIsRunning "underscore-mcp.exe" "underscore-mcp"
  !insertmacro CheckIfAppIsRunning "${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  ; Windows does not let a program be overwritten while another one, such as a virus scanner, still reads it. A silent
  ; installation would pass over it, keep the old program and end as if all was well.
  StrCpy $R8 0
  ${Do}
    !insertmacro MoveAside "underscore-mcp.exe"
    ${If} $R9 = 1
      !insertmacro MoveAside "${MAINBINARYNAME}.exe"
      ${If} $R9 = 1
        ${ExitDo}
      ${EndIf}
      ; Both are of one version, or the old one stays whole.
      Rename "$INSTDIR\underscore-mcp.exe.old" "$INSTDIR\underscore-mcp.exe"
    ${EndIf}
    IntOp $R8 $R8 + 1
    ${If} $R8 = 40
      !insertmacro Say $1 "다른 프로그램이 Underscore 의 파일을 쓰고 있어 설치하지 못했습니다. 잠시 뒤 다시 실행해 주세요." "Another program is using the files of Underscore, so it could not be installed. Please run this again in a moment."
      MessageBox MB_ICONSTOP "$1" /SD IDOK
      SetErrorLevel 3
      Quit
    ${EndIf}
    Sleep 500
  ${Loop}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro DeleteOld
  ; Without the page, in a silent installation, what is there stays.
  ${If} $IsHeadless == 1
    FileOpen $0 "$INSTDIR\headless" w
    FileClose $0
  ${ElseIf} $IsHeadless == 0
    Delete "$INSTDIR\headless"
  ${EndIf}
  ${If} $WantedModels != ""
    nsExec::ExecToLog '"$INSTDIR\underscore-mcp.exe" fetch$WantedModels'
    Pop $0
    ${If} $0 != 0
      !insertmacro Say $1 "모델을 다 받지 못했습니다. Underscore 의 설정에서 다시 받을 수 있습니다." "Not all models could be fetched. The settings of Underscore can fetch them again."
      MessageBox MB_ICONINFORMATION "$1" /SD IDOK
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "underscore-mcp.exe" "underscore-mcp"
  ; Before the folder is removed, which has to be empty for it.
  Delete "$INSTDIR\headless"
  !insertmacro DeleteOld
!macroend
