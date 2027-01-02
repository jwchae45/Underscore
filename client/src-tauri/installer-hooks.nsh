!include LogicLib.nsh
!include Sections.nsh
; Written while the app is built: the names, licences and sizes of the models.
!include "${__FILEDIR__}\gen\installer-models.nsh"

Var HasViewer
Var HasMissed

; The languages are declared after this file is read.
!macro Texts
  SetFont /LANG=${LANG_KOREAN} "맑은 고딕" 9
  SetFont /LANG=${LANG_ENGLISH} "Segoe UI" 9
  LangString WelcomeTitle ${LANG_KOREAN} "${PRODUCTNAME} 설치"
  LangString WelcomeTitle ${LANG_ENGLISH} "Install ${PRODUCTNAME}"
  LangString WelcomeText ${LANG_KOREAN} "이 컴퓨터에 ${PRODUCTNAME} ${VERSION} 을 설치합니다.$\r$\n$\r$\n계속하려면 [다음] 을 누르세요."
  LangString WelcomeText ${LANG_ENGLISH} "This installs ${PRODUCTNAME} ${VERSION} on this computer.$\r$\n$\r$\nClick Next to continue."
  LangString ComponentsTitle ${LANG_KOREAN} "구성 요소 선택"
  LangString ComponentsTitle ${LANG_ENGLISH} "Choose Components"
  LangString ComponentsText ${LANG_KOREAN} "설치할 구성 요소를 선택하세요."
  LangString ComponentsText ${LANG_ENGLISH} "Choose what to install."
  LangString DescriptionTitle ${LANG_KOREAN} "설명"
  LangString DescriptionTitle ${LANG_ENGLISH} "Description"
  LangString DescriptionHint ${LANG_KOREAN} "항목에 마우스를 올리면 설명이 표시됩니다."
  LangString DescriptionHint ${LANG_ENGLISH} "Point at an item to see its description."
  LangString DirectoryTitle ${LANG_KOREAN} "설치 위치"
  LangString DirectoryTitle ${LANG_ENGLISH} "Install Location"
  LangString DirectoryText ${LANG_KOREAN} "${PRODUCTNAME} 를 설치할 폴더를 선택하세요."
  LangString DirectoryText ${LANG_ENGLISH} "Choose the folder to install ${PRODUCTNAME} in."
  LangString DirectoryLabel ${LANG_KOREAN} "설치 폴더"
  LangString DirectoryLabel ${LANG_ENGLISH} "Destination Folder"
  LangString InstallingTitle ${LANG_KOREAN} "설치 중"
  LangString InstallingTitle ${LANG_ENGLISH} "Installing"
  LangString InstallingText ${LANG_KOREAN} "잠시 기다려 주세요."
  LangString InstallingText ${LANG_ENGLISH} "Please wait."
  LangString InstalledTitle ${LANG_KOREAN} "설치 완료"
  LangString InstalledTitle ${LANG_ENGLISH} "Installation Complete"
  LangString InstalledText ${LANG_KOREAN} "${PRODUCTNAME} 를 설치했습니다."
  LangString InstalledText ${LANG_ENGLISH} "${PRODUCTNAME} was installed."
  LangString RunText ${LANG_KOREAN} "${PRODUCTNAME} 실행"
  LangString RunText ${LANG_ENGLISH} "Run ${PRODUCTNAME}"
  LangString ServerName ${LANG_KOREAN} "MCP 서버"
  LangString ServerName ${LANG_ENGLISH} "MCP server"
  LangString ServerAbout ${LANG_KOREAN} "AI 앱에서 논문을 읽고 검색합니다."
  LangString ServerAbout ${LANG_ENGLISH} "Lets AI apps read and search papers."
  LangString ViewerName ${LANG_KOREAN} "뷰어"
  LangString ViewerName ${LANG_ENGLISH} "Viewer"
  LangString ViewerAbout ${LANG_KOREAN} "논문을 읽고 하이라이트와 노트를 남깁니다."
  LangString ViewerAbout ${LANG_ENGLISH} "Read papers, highlight and take notes."
  LangString ModelsName ${LANG_KOREAN} "AI 모델"
  LangString ModelsName ${LANG_ENGLISH} "AI models"
  LangString ModelsAbout ${LANG_KOREAN} "이 컴퓨터에서 실행되는 모델입니다.$\r$\n설치한 뒤 설정에서 받을 수도 있습니다."
  LangString ModelsAbout ${LANG_ENGLISH} "Models that run on this computer.$\r$\nThey can also be downloaded later in Settings."
  LangString TranslationAbout ${LANG_KOREAN} "번역"
  LangString TranslationAbout ${LANG_ENGLISH} "Translation"
  LangString FormulasAbout ${LANG_KOREAN} "수식 인식"
  LangString FormulasAbout ${LANG_ENGLISH} "Formula recognition"
  LangString MeaningsAbout ${LANG_KOREAN} "의미 검색"
  LangString MeaningsAbout ${LANG_ENGLISH} "Semantic search"
  LangString ModelsMissed ${LANG_KOREAN} "모델을 다 받지 못했습니다. ${PRODUCTNAME} 의 설정에서 다시 받을 수 있습니다."
  LangString ModelsMissed ${LANG_ENGLISH} "Not all models could be downloaded. They can be downloaded again in Settings."
  LangString FilesInUse ${LANG_KOREAN} "다른 프로그램이 ${PRODUCTNAME} 의 파일을 쓰고 있어 설치하지 못했습니다. 잠시 뒤 다시 실행해 주세요."
  LangString FilesInUse ${LANG_ENGLISH} "Another program is using the files of ${PRODUCTNAME}, so it could not be installed. Please run this again in a moment."
!macroend

!macro Model ID KIND KEY
  Section "${MODEL_${KEY}_NAME}" ${ID}
    AddSize ${MODEL_${KEY}_KB}
    DetailPrint "${MODEL_${KEY}_NAME}"
    nsExec::ExecToLog '"$INSTDIR\underscore-mcp.exe" fetch ${KIND}'
    Pop $0
    ${If} $0 != 0
      StrCpy $HasMissed 1
    ${EndIf}
  SectionEnd
!macroend

!macro Components
  ; Comes with the app itself, which the section before copies.
  Section "$(ServerName)" Server
    SectionIn RO
  SectionEnd
  Section "$(ViewerName)" Viewer
    StrCpy $HasViewer 1
  SectionEnd
  SectionGroup /e "$(ModelsName)" Models
    !insertmacro Model Translation translation TRANSLATION
    !insertmacro Model Formulas formulas FORMULAS
    !insertmacro Model Meanings meanings MEANINGS
  SectionGroupEnd
  Section "-Choice"
    ; An installation without questions keeps what is there.
    ${IfNot} ${Silent}
    ${AndIf} $PassiveMode <> 1
      ${If} $HasViewer = 1
        Delete "$INSTDIR\headless"
      ${Else}
        FileOpen $0 "$INSTDIR\headless" w
        FileClose $0
      ${EndIf}
    ${EndIf}
    ${If} $HasMissed = 1
      MessageBox MB_ICONINFORMATION "$(ModelsMissed)" /SD IDOK
    ${EndIf}
  SectionEnd

  !insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${Server} "$(ServerAbout)"
    !insertmacro MUI_DESCRIPTION_TEXT ${Viewer} "$(ViewerAbout)"
    !insertmacro MUI_DESCRIPTION_TEXT ${Models} "$(ModelsAbout)"
    !insertmacro MUI_DESCRIPTION_TEXT ${Translation} "$(TranslationAbout)$\r$\n${MODEL_TRANSLATION_MB} MB, ${MODEL_TRANSLATION_LICENSE}"
    !insertmacro MUI_DESCRIPTION_TEXT ${Formulas} "$(FormulasAbout)$\r$\n${MODEL_FORMULAS_MB} MB, ${MODEL_FORMULAS_LICENSE}"
    !insertmacro MUI_DESCRIPTION_TEXT ${Meanings} "$(MeaningsAbout)$\r$\n${MODEL_MEANINGS_MB} MB, ${MODEL_MEANINGS_LICENSE}"
  !insertmacro MUI_FUNCTION_DESCRIPTION_END

  Function ChooseComponents
    ${If} ${Silent}
    ${OrIf} $PassiveMode = 1
      !insertmacro UnselectSection ${Translation}
      !insertmacro UnselectSection ${Formulas}
      !insertmacro UnselectSection ${Meanings}
    ${ElseIf} ${FileExists} "$INSTDIR\headless"
      !insertmacro UnselectSection ${Viewer}
      Call .onSelChange
    ${EndIf}
  FunctionEnd

  ; Nothing but the viewer translates.
  Function .onSelChange
    ${If} ${SectionIsSelected} ${Viewer}
      !insertmacro ClearSectionFlag ${Translation} ${SF_RO}
    ${Else}
      !insertmacro UnselectSection ${Translation}
      !insertmacro SetSectionFlag ${Translation} ${SF_RO}
    ${EndIf}
  FunctionEnd
!macroend

; The page leaves room for texts above its controls, which are not used. In thousandths of the page.
!macro Place ID X Y W H
  GetDlgItem $4 $0 ${ID}
  IntOp $5 $2 * ${X}
  IntOp $5 $5 / 1000
  IntOp $6 $3 * ${Y}
  IntOp $6 $6 / 1000
  IntOp $7 $2 * ${W}
  IntOp $7 $7 / 1000
  IntOp $8 $3 * ${H}
  IntOp $8 $8 / 1000
  System::Call "user32::MoveWindow(p r4, i r5, i r6, i r7, i r8, i 1)"
!macroend
!macro Hide ID
  GetDlgItem $4 $0 ${ID}
  ShowWindow $4 0
!macroend
!macro MeasurePage
  FindWindow $0 "#32770" "" $HWNDPARENT
  System::Call "user32::GetClientRect(p r0, @ r1)"
  System::Call "*$1(i, i, i .r2, i .r3)"
!macroend
Function ShowComponents
  !insertmacro MeasurePage
  !insertmacro Hide 1006
  !insertmacro Hide 1022
  !insertmacro Place 1032 0 0 1000 600
  !insertmacro Place 1042 0 630 1000 250
  !insertmacro Place 1043 20 715 960 150
  !insertmacro Place 1023 0 920 1000 80
FunctionEnd
Function ShowDirectory
  !insertmacro MeasurePage
  !insertmacro Hide 1006
  !insertmacro Place 1020 0 0 1000 270
  !insertmacro Place 1019 30 110 690 90
  !insertmacro Place 1001 750 100 220 110
  !insertmacro Place 1023 0 330 1000 75
  !insertmacro Place 1024 0 410 1000 75
  ; A page that is always passed over follows, so the button would only say that there is a next one.
  GetDlgItem $4 $HWNDPARENT 1
  SendMessage $4 ${WM_SETTEXT} 0 "STR:$(^InstallBtn)"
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
      MessageBox MB_ICONSTOP "$(FilesInUse)" /SD IDOK
      SetErrorLevel 3
      Quit
    ${EndIf}
    Sleep 500
  ${Loop}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro DeleteOld
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "underscore-mcp.exe" "underscore-mcp"
  ; Before the folder is removed, which has to be empty for it.
  Delete "$INSTDIR\headless"
  !insertmacro DeleteOld
!macroend
