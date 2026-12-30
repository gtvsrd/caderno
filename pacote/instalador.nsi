; Instalador do Windows, só para o usuário atual, sem pedir administrador.
; Uso: makensis -DVERSAO=1.0.0 -DBIN=caminho\caderno.exe -DSAIDA=caminho\Caderno-instalador.exe pacote\instalador.nsi
Unicode true
!include MUI2.nsh
Name "Caderno"
OutFile "${SAIDA}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Caderno"
SetCompressor /SOLID lzma
!define UNI "Software\Microsoft\Windows\CurrentVersion\Uninstall\Caderno"
!define MUI_ICON "..\crates\app\recursos\icone.ico"
!define MUI_UNICON "..\crates\app\recursos\icone.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\caderno.exe"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"

; Um programa aberto não pode ser trocado: pede para fechar antes.
!macro FECHADO un
Function ${un}fechado
  de_novo:
  IfFileExists "$INSTDIR\caderno.exe" 0 fim
  ClearErrors
  FileOpen $0 "$INSTDIR\caderno.exe" a
  IfErrors 0 livre
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "O Caderno está aberto. Feche a janela dele e tente de novo." /SD IDCANCEL IDRETRY de_novo
  SetErrorLevel 2
  Quit
  livre:
  FileClose $0
  fim:
FunctionEnd
!macroend
!insertmacro FECHADO ""
!insertmacro FECHADO "un."

Section
  Call fechado
  SetOutPath "$INSTDIR"
  File "/oname=caderno.exe" "${BIN}"
  File "/oname=LICENCA.txt" "..\LICENSE"
  File "/oname=STIX-Two-Math.txt" "..\crates\app\recursos\formulas-LICENCA.txt"
  CreateShortcut "$SMPROGRAMS\Caderno.lnk" "$INSTDIR\caderno.exe"
  WriteUninstaller "$INSTDIR\desinstalar.exe"
  WriteRegStr HKCU "${UNI}" "DisplayName" "Caderno"
  WriteRegStr HKCU "${UNI}" "DisplayVersion" "${VERSAO}"
  WriteRegStr HKCU "${UNI}" "DisplayIcon" "$INSTDIR\caderno.exe"
  WriteRegStr HKCU "${UNI}" "Publisher" "gtvsrd"
  WriteRegStr HKCU "${UNI}" "UninstallString" '"$INSTDIR\desinstalar.exe"'
  WriteRegStr HKCU "${UNI}" "QuietUninstallString" '"$INSTDIR\desinstalar.exe" /S'
  WriteRegDWORD HKCU "${UNI}" "NoModify" 1
  WriteRegDWORD HKCU "${UNI}" "NoRepair" 1
SectionEnd

; As notas não são apagadas.
Section "Uninstall"
  Call un.fechado
  Delete "$INSTDIR\caderno.exe"
  Delete "$INSTDIR\LICENCA.txt"
  Delete "$INSTDIR\STIX-Two-Math.txt"
  Delete "$INSTDIR\desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Caderno.lnk"
  DeleteRegKey HKCU "${UNI}"
SectionEnd
