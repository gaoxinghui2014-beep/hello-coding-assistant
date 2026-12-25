; coding-assistant.nsi — NSIS installer for Coding Assistant (Windows)
;
; Requirements (see https://github.com/coding-assistant-hq/CodingAssistant/issues/1983):
;   - Install coding-assistant.exe and ca.exe side-by-side (single binary, no coding-assistant-tui.exe)
;   - Default to %LOCALAPPDATA%\Programs\CodingAssistant\bin
;   - Add install dir to current-user PATH
;   - Uninstaller removes the PATH entry
;   - Install coding-assistant.bat and a current-user Start Menu shortcut (#1854)
;   - Uninstaller removes the launcher and shortcut
;
; Usage:
;   1. Place the binaries next to this script (coding-assistant.bat is already here):
;        coding-assistant.exe
;        ca.exe
;   2. Build:
;        makensis /DVERSION=1.2.3 coding-assistant.nsi
;   3. Output: CodingAssistantSetup.exe (in current directory)

;--------------------------------
; Includes
;--------------------------------
!include "MUI2.nsh"
!include "FileFunc.nsh"

;--------------------------------
; General
;--------------------------------
!ifndef VERSION
  !define VERSION "0.0.0"
!endif

!define PRODUCT_NAME "Coding Assistant"
!define PRODUCT_PUBLISHER "Hmbown"
!define PRODUCT_WEB_SITE "https://github.com/coding-assistant-hq/CodingAssistant"

Name "${PRODUCT_NAME} ${VERSION}"
OutFile "CodingAssistantSetup.exe"
InstallDir "$LOCALAPPDATA\Programs\CodingAssistant"
RequestExecutionLevel user
BrandingText "${PRODUCT_NAME} Installer"

;--------------------------------
; Interface Settings
;--------------------------------
!define MUI_ABORTWARNING
!define MUI_ICON "${NSISDIR}\Contrib\Graphics\Icons\modern-install.ico"
!define MUI_UNICON "${NSISDIR}\Contrib\Graphics\Icons\modern-uninstall.ico"

;--------------------------------
; Pages
;--------------------------------
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\..\LICENSE"
!ifdef COMPILED_HOST
!insertmacro MUI_PAGE_COMPONENTS
!endif
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

;--------------------------------
; Languages
;--------------------------------
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

;--------------------------------
; Installer Sections
;--------------------------------
!macro ReadInstallOwner
  StrCpy $1 ""
  ClearErrors
  FileOpen $0 "$INSTDIR\.coding-assistant-install" r
  ${IfNot} ${Errors}
    FileRead $0 $1
    FileClose $0
  ${EndIf}
!macroend

!macro PrepareOwnershipCheck
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\CodingAssistant.Setup") p.r0 ?e'
  Pop $1
  ${If} $0 == 0
  ${OrIf} $1 == 183
    IfSilent +2
      MessageBox MB_ICONSTOP|MB_OK "Another Coding Assistant setup or uninstall may be running. Try again when it has finished."
    SetErrorLevel 1
    Abort
  ${EndIf}
  InitPluginsDir
  File "/oname=$PLUGINSDIR\ownership.ps1" "update-user-path.ps1"
!macroend

!macro CheckOwnership OPERATION
  ClearErrors
  StrCpy $0 -1
  ExecWait '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\ownership.ps1" -Operation ${OPERATION} -Entry "$INSTDIR\bin" -Shortcut "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk"' $0
  ${If} ${Errors}
  ${OrIf} $0 != 0
    DetailPrint "Coding Assistant ownership or PATH check failed (${OPERATION}, exit $0)."
    IfSilent +2
      MessageBox MB_ICONSTOP|MB_OK "Coding Assistant could not verify this folder, its registration or your PATH. Check the installed location in Apps. After an interrupted plugin host setup, retry the same package in that folder with the host selected."
    !if "${OPERATION}" == "CheckHost"
      SetErrorLevel 11
    !else
      SetErrorLevel 1
    !endif
    Abort
  ${EndIf}
!macroend

Section "Install" SecInstall
  SectionIn RO
  !insertmacro PrepareOwnershipCheck
!ifdef COMPILED_HOST
  Call CheckSelectedHost
!else
  !insertmacro CheckOwnership CheckInstall
!endif
  ${If} ${FileExists} "$INSTDIR\coding-assistant-notices"
  ${OrIf} ${FileExists} "$INSTDIR\.coding-assistant-install"
  ${OrIf} ${FileExists} "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk"
  ${OrIf} ${FileExists} "$INSTDIR\Uninstall.exe"
  ${OrIf} ${FileExists} "$INSTDIR\update-user-path.ps1"
  ${OrIf} ${FileExists} "$INSTDIR\bin\coding-assistant.exe"
  ${OrIf} ${FileExists} "$INSTDIR\bin\ca.exe"
  ${OrIf} ${FileExists} "$INSTDIR\bin\coding-assistant.bat"
  ${OrIf} ${FileExists} "$INSTDIR\bin\.coding-assistant-install.sha256"
  ${OrIf} ${FileExists} "$INSTDIR\bin\coding-assistant-extension-host.exe"
  ${OrIf} ${FileExists} "$INSTDIR\bin\coding-assistant-extension-host.LICENSES.txt"
  ${OrIf} ${FileExists} "$INSTDIR\bin\coding-assistant-extension-host.relink-source.tar.gz"
  ${OrIf} ${FileExists} "$INSTDIR\bin\coding-assistant-extension-host.release.json"
    !insertmacro ReadInstallOwner
    ReadRegStr $0 HKCU "Software\${PRODUCT_NAME}" "NoticesDir"
    ReadRegStr $2 HKCU "Software\${PRODUCT_NAME}" "PendingInstallDir"
    ${If} $0 != "$INSTDIR\coding-assistant-notices"
    ${AndIf} $2 != "$INSTDIR"
      StrCpy $1 ""
    ${EndIf}
    ${If} $1 != "Coding Assistant"
      IfSilent +2
        MessageBox MB_ICONSTOP|MB_OK "Setup found files it cannot verify as part of a previous Coding Assistant installation. Choose another installation directory."
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${EndIf}
  SetOutPath "$INSTDIR"
  ClearErrors
  WriteRegStr HKCU "Software\${PRODUCT_NAME}" "PendingInstallDir" "$INSTDIR"
  ${If} ${Errors}
    SetErrorLevel 1
    Abort
  ${EndIf}
  ${IfNot} ${FileExists} "$INSTDIR\.coding-assistant-install"
    ClearErrors
    GetTempFileName $0 "$INSTDIR"
    ${IfNot} ${Errors}
      FileOpen $1 "$0" w
      ${IfNot} ${Errors}
        FileWrite $1 "Coding Assistant"
        FileClose $1
        ${IfNot} ${Errors}
          Rename "$0" "$INSTDIR\.coding-assistant-install"
        ${EndIf}
      ${EndIf}
    ${EndIf}
    !insertmacro ReadInstallOwner
    ${If} $1 != "Coding Assistant"
      IfSilent +2
        MessageBox MB_ICONSTOP|MB_OK "Coding Assistant could not record ownership of $INSTDIR. Retry setup in the same folder."
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${EndIf}
  File "update-user-path.ps1"
  ClearErrors
  WriteRegStr HKCU "Software\${PRODUCT_NAME}" "NoticesDir" "$INSTDIR\coding-assistant-notices"
  ${If} ${Errors}
    SetErrorLevel 1
    Abort
  ${EndIf}
  SetOutPath "$INSTDIR\coding-assistant-notices"
  File "..\..\LICENSE"
  File "..\..\THIRD_PARTY_NOTICES.md"
  SetOutPath "$INSTDIR\coding-assistant-notices\docs"
  File "..\..\docs\THIRD_PARTY_NOTICES.md"

  SetOutPath "$INSTDIR\bin"

  ; Copy binaries (single binary) and the Windows Terminal launcher (#1854)
  File "coding-assistant.exe"
  File "ca.exe"
  File "coding-assistant.bat"

  ; Write uninstaller
  ClearErrors
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\${PRODUCT_NAME}"
  CreateShortCut "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk" "$INSTDIR\bin\coding-assistant.bat" "" "$INSTDIR\bin\coding-assistant.exe" 0

  ; Store install directory for uninstaller
  WriteRegStr HKCU "Software\${PRODUCT_NAME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "DisplayName" "${PRODUCT_NAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "UninstallString" "$\"$INSTDIR\Uninstall.exe$\""
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "QuietUninstallString" "$\"$INSTDIR\Uninstall.exe$\" /S"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "Publisher" "${PRODUCT_PUBLISHER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "URLInfoAbout" "${PRODUCT_WEB_SITE}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "DisplayVersion" "${VERSION}"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "NoRepair" 1

  ${If} ${Errors}
    SetErrorLevel 1
    Abort
  ${EndIf}

  ; NSIS strings default to 1024 characters. ReadRegStr returns an empty string
  ; when a registry value exceeds that limit, which used to make a long user
  ; PATH look absent and overwrite it. Use PowerShell/.NET registry APIs so the
  ; complete raw value and its REG_SZ/REG_EXPAND_SZ kind are preserved.
  !insertmacro CheckOwnership Add
  ClearErrors
  DeleteRegValue HKCU "Software\${PRODUCT_NAME}" "PendingInstallDir"
  ${If} ${Errors}
    SetErrorLevel 1
    Abort
  ${EndIf}
  SendMessage ${HWND_BROADCAST} ${WM_WININICHANGE} 0 "STR:Environment" /TIMEOUT=5000

  ; Calculate and store installed size
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "EstimatedSize" "$0"
SectionEnd

;--------------------------------
; Uninstaller Section
;--------------------------------
; Only a reviewed release build defines COMPILED_HOST. The component is
; explicitly opt-in and never changes [extension_host] runtime = "node".
!ifdef COMPILED_HOST
!macro ExtractHost
  File "coding-assistant-extension-host.exe"
  File "coding-assistant-extension-host.LICENSES.txt"
  File "coding-assistant-extension-host.relink-source.tar.gz"
  File "coding-assistant-extension-host.release.json"
!macroend

Section /o "Compiled plugin host (Bun, opt-in)" SecCompiledHost
  ClearErrors
  WriteRegStr HKCU "Software\${PRODUCT_NAME}" "PendingCompiledHostDir" "$INSTDIR\bin"
  ${If} ${Errors}
    SetErrorLevel 1
    Abort
  ${EndIf}
  ClearErrors
  SetOutPath "$INSTDIR\bin"
  ${If} ${Errors}
    SetErrorLevel 12
    Abort
  ${EndIf}
  !insertmacro ExtractHost
  ${If} ${Errors}
    SetErrorLevel 1
    Abort
  ${EndIf}
  ClearErrors
  WriteRegStr HKCU "Software\${PRODUCT_NAME}" "CompiledHostDir" "$INSTDIR\bin"
  ${If} ${Errors}
    SetErrorLevel 1
    Abort
  ${EndIf}
  WriteRegDWORD HKCU "Software\${PRODUCT_NAME}" "CompiledHostInstalled" 1
  ${If} ${Errors}
    SetErrorLevel 1
    Abort
  ${EndIf}
  ClearErrors
  DeleteRegValue HKCU "Software\${PRODUCT_NAME}" "PendingCompiledHostDir"
  ${If} ${Errors}
    SetErrorLevel 1
    Abort
  ${EndIf}
SectionEnd

Function CheckSelectedHost
  SectionGetFlags ${SecCompiledHost} $0
  IntOp $0 $0 & 1
  ${If} $0 != 0
    ReadRegStr $1 HKCU "Software\${PRODUCT_NAME}" "PendingCompiledHostDir"
    ${If} $1 == "$INSTDIR\bin"
      ClearErrors
      SetOutPath "$PLUGINSDIR\host-check"
      ${If} ${Errors}
        SetErrorLevel 13
        Abort
      ${EndIf}
      !insertmacro ExtractHost
      ${If} ${Errors}
        SetErrorLevel 14
        Abort
      ${EndIf}
    ${EndIf}
    !insertmacro CheckOwnership CheckHost
  ${Else}
    !insertmacro CheckOwnership CheckInstall
  ${EndIf}
FunctionEnd
!endif

!macro RemoveOwnedFile FILE
  ${If} ${FileExists} "${FILE}"
    ClearErrors
    Delete "${FILE}"
    ${If} ${Errors}
      DetailPrint "Could not remove ${FILE}."
      IntOp $R9 $R9 + 1
    ${EndIf}
  ${EndIf}
!macroend

!macro RemoveOwnedDir DIR
  ClearErrors
  RMDir "${DIR}"
  ${If} ${Errors}
    ${IfNot} ${FileExists} "${DIR}\*.*"
      ${If} ${FileExists} "${DIR}"
        DetailPrint "Could not remove empty directory ${DIR}."
        IntOp $R9 $R9 + 1
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

Section "Uninstall"
  !insertmacro PrepareOwnershipCheck
  StrCpy $R9 0
  Call un.RequireOwnership

  ; Remove only Coding Assistant's exact entry before deleting the helper. The helper
  ; handles PATH values longer than NSIS_MAX_STRLEN without truncation.
  !insertmacro CheckOwnership Remove
  SendMessage ${HWND_BROADCAST} ${WM_WININICHANGE} 0 "STR:Environment" /TIMEOUT=5000

  ; Remove binaries, launcher, and Start Menu shortcut (single binary)
  !insertmacro CheckOwnership CheckRemove
  !insertmacro RemoveOwnedFile "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk"
  !insertmacro RemoveOwnedDir "$SMPROGRAMS\${PRODUCT_NAME}"

  !insertmacro RemoveOwnedFile "$INSTDIR\bin\coding-assistant.exe"
  !insertmacro RemoveOwnedFile "$INSTDIR\bin\ca.exe"
  !insertmacro RemoveOwnedFile "$INSTDIR\bin\coding-assistant.bat"
  ReadRegStr $0 HKCU "Software\${PRODUCT_NAME}" "NoticesDir"
  ${If} $0 == "$INSTDIR\coding-assistant-notices"
    ${If} ${FileExists} "$INSTDIR\coding-assistant-notices\LICENSE"
      !insertmacro RemoveOwnedFile "$INSTDIR\coding-assistant-notices\LICENSE"
    ${EndIf}
    ${If} ${FileExists} "$INSTDIR\coding-assistant-notices\THIRD_PARTY_NOTICES.md"
      !insertmacro RemoveOwnedFile "$INSTDIR\coding-assistant-notices\THIRD_PARTY_NOTICES.md"
    ${EndIf}
    ${If} ${FileExists} "$INSTDIR\coding-assistant-notices\docs\THIRD_PARTY_NOTICES.md"
      !insertmacro RemoveOwnedFile "$INSTDIR\coding-assistant-notices\docs\THIRD_PARTY_NOTICES.md"
    ${EndIf}
    !insertmacro RemoveOwnedDir "$INSTDIR\coding-assistant-notices\docs"
    !insertmacro RemoveOwnedDir "$INSTDIR\coding-assistant-notices"
  ${EndIf}
  !insertmacro RemoveOwnedFile "$INSTDIR\bin\.coding-assistant-install.sha256"
  ReadRegDWORD $R0 HKCU "Software\${PRODUCT_NAME}" "CompiledHostInstalled"
  ReadRegStr $R1 HKCU "Software\${PRODUCT_NAME}" "CompiledHostDir"
  ${If} $R0 == 1
  ${AndIf} $R1 == "$INSTDIR\bin"
    !insertmacro RemoveOwnedFile "$INSTDIR\bin\coding-assistant-extension-host.exe"
    !insertmacro RemoveOwnedFile "$INSTDIR\bin\coding-assistant-extension-host.LICENSES.txt"
    !insertmacro RemoveOwnedFile "$INSTDIR\bin\coding-assistant-extension-host.relink-source.tar.gz"
    !insertmacro RemoveOwnedFile "$INSTDIR\bin\coding-assistant-extension-host.release.json"
  ${EndIf}
  ${If} $R9 == 0
    Call un.RequireOwnership
    !insertmacro CheckOwnership CheckRemove
    !insertmacro RemoveOwnedFile "$INSTDIR\update-user-path.ps1"
  ${EndIf}
  ${If} $R9 == 0
    !insertmacro RemoveOwnedFile "$INSTDIR\Uninstall.exe"
  ${EndIf}
  ${If} $R9 == 0
    ClearErrors
    DeleteRegValue HKCU "Software\${PRODUCT_NAME}" "NoticesDir"
    ${If} ${Errors}
      IntOp $R9 $R9 + 1
    ${EndIf}
    ReadRegStr $0 HKCU "Software\${PRODUCT_NAME}" "InstallDir"
    ${If} $0 == "$INSTDIR"
      ClearErrors
      DeleteRegValue HKCU "Software\${PRODUCT_NAME}" "InstallDir"
      ${If} ${Errors}
        DetailPrint "Could not remove the Coding Assistant InstallDir registry value."
        IntOp $R9 $R9 + 1
      ${EndIf}
    ${EndIf}
    ClearErrors
    ReadRegDWORD $R0 HKCU "Software\${PRODUCT_NAME}" "CompiledHostInstalled"
    ReadRegStr $R1 HKCU "Software\${PRODUCT_NAME}" "CompiledHostDir"
    ${If} $R0 == 1
    ${AndIf} $R1 == "$INSTDIR\bin"
      ClearErrors
      DeleteRegValue HKCU "Software\${PRODUCT_NAME}" "CompiledHostInstalled"
      DeleteRegValue HKCU "Software\${PRODUCT_NAME}" "CompiledHostDir"
      ${If} ${Errors}
        DetailPrint "Could not remove the Coding Assistant compiled host registration."
        IntOp $R9 $R9 + 1
      ${EndIf}
    ${EndIf}
    ClearErrors
    DeleteRegKey /ifempty HKCU "Software\${PRODUCT_NAME}"
    ClearErrors
    ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "UninstallString"
    ReadRegStr $1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "QuietUninstallString"
    ${If} $0 == '"$INSTDIR\Uninstall.exe"'
    ${AndIf} $1 == '"$INSTDIR\Uninstall.exe" /S'
      ClearErrors
      DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"
      ${If} ${Errors}
        DetailPrint "Could not remove the Coding Assistant uninstall registration."
        IntOp $R9 $R9 + 1
      ${EndIf}
    ${EndIf}
  ${EndIf}

  ${If} $R9 == 0
    !insertmacro RemoveOwnedFile "$INSTDIR\.coding-assistant-install"
  ${EndIf}

  !insertmacro RemoveOwnedDir "$INSTDIR\bin"
  !insertmacro RemoveOwnedDir "$INSTDIR"

  ${If} $R9 > 0
    DetailPrint "Coding Assistant uninstall did not remove $R9 item(s)."
    IfSilent +2
      MessageBox MB_ICONEXCLAMATION|MB_OK "Coding Assistant uninstall did not remove $R9 item(s). Check the uninstall details and registration. Close open applications before retrying from the registered folder."
    SetErrorLevel 1
  ${EndIf}
SectionEnd

Function un.RequireOwnership
  !insertmacro ReadInstallOwner
  ReadRegStr $0 HKCU "Software\${PRODUCT_NAME}" "InstallDir"
  ReadRegStr $2 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "UninstallString"
  ReadRegStr $3 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}" "QuietUninstallString"
  ${If} $1 != "Coding Assistant"
  ${OrIf} $0 != "$INSTDIR"
  ${OrIf} $2 != '"$INSTDIR\Uninstall.exe"'
  ${OrIf} $3 != '"$INSTDIR\Uninstall.exe" /S'
    DetailPrint "Refusing to uninstall without consistent Coding Assistant ownership of $INSTDIR."
    IfSilent +2
      MessageBox MB_ICONSTOP|MB_OK "Coding Assistant cannot verify that this uninstaller belongs to the current installation. Check the location in Apps."
    SetErrorLevel 1
    Abort
  ${EndIf}
FunctionEnd
