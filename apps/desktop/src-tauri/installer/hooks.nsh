; Klauvie's additions to Tauri's NSIS template. `tauri.installer.conf.json` names this file.
;
; - The program goes to %LOCALAPPDATA%\Programs\Klauvie. Tauri's own default is
;   %LOCALAPPDATA%\Klauvie, where the user's data lies; the two must never mix.
; - `klauvie-hook.exe` may be running at any moment, so it is replaced by renaming.
; - The uninstaller offers to take Klauvie's hooks out of the providers' settings. The work itself
;   is done by Klauvie's program (`crates/klauvie-app/src/uninstall.rs`), which knows its own entries.

!include WinVer.nsh

; The desktop shortcut is offered, not preselected.
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!define MUI_CUSTOMFUNCTION_GUIINIT KlauvieGuiInit

; Room for both versions of every file while one replaces the other.
!define /ifndef KLAUVIE_NEEDED_MB 200
!define KLAUVIE_TURKISH 1055
; Exit codes of the program's uninstall steps: this bit says that the step ran to its end.
!define KLAUVIE_FINISHED 64
!define KLAUVIE_LEFT_CLAUDE 1
!define KLAUVIE_LEFT_CODEX 2
!define KLAUVIE_LEFT_PROJECTS 4
!define KLAUVIE_LEFT_BRIDGE 8

Var KlauvieText
Var KlauvieNumber
Var KlauvieExitCode
Var KlauvieInPlace
Var KlauvieAnswer

; Language strings cannot be added from here, because this file is read before the languages.
!macro KlauvieSay english turkish
  ${If} $LANGUAGE = ${KLAUVIE_TURKISH}
    StrCpy $KlauvieText "${turkish}"
  ${Else}
    StrCpy $KlauvieText "${english}"
  ${EndIf}
!macroend

!macro KlauvieStop english turkish
  !insertmacro KlauvieSay "${english}" "${turkish}"
  MessageBox MB_ICONSTOP "$KlauvieText" /SD IDOK
  SetErrorLevel 2
  Abort "$KlauvieText"
!macroend

; Moves an install folder that is the data folder, or lies in it.
!macro KlauvieKeepOutOfData
  StrLen $KlauvieNumber "$LOCALAPPDATA\${PRODUCTNAME}\"
  StrCpy $KlauvieText "$INSTDIR\" $KlauvieNumber
  ${If} $KlauvieText == "$LOCALAPPDATA\${PRODUCTNAME}\"
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${PRODUCTNAME}"
  ${EndIf}
!macroend

; The template calls this between two pages, the only place where functions and sections can be
; added that run before its own.
!macro NSIS_HOOK_PREFINISHPAGE
  Function KlauvieGuiInit
    !insertmacro KlauvieKeepOutOfData
    ; An update keeps the installed version's files and settings. Uninstalling first stays possible.
    ReadRegStr $KlauvieText SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${If} $KlauvieText != ""
      nsis_tauri_utils::SemverCompare "${VERSION}" "$KlauvieText"
      Pop $KlauvieNumber
      ${If} $KlauvieNumber = 1
        StrCpy $ReinstallPageCheck 2
      ${EndIf}
    ${EndIf}
  FunctionEnd

  Section KlauvieChecks
    ${IfNot} ${AtLeastWin10}
    ${OrIfNot} ${RunningX64}
      !insertmacro KlauvieStop "${PRODUCTNAME} needs 64-bit Windows 10 or Windows 11." \
        "${PRODUCTNAME} için 64 bit Windows 10 veya Windows 11 gerekir."
    ${EndIf}
    ; Again for a silent installation, and for a folder chosen by hand.
    !insertmacro KlauvieKeepOutOfData
    ; Checked before the first file is replaced: a full disk must not leave half a program.
    ${GetRoot} "$INSTDIR" $KlauvieText
    ${DriveSpace} "$KlauvieText\" "/D=F /S=M" $KlauvieNumber
    ${If} $KlauvieNumber < ${KLAUVIE_NEEDED_MB}
      !insertmacro KlauvieStop "There is not enough free space. ${PRODUCTNAME} needs ${KLAUVIE_NEEDED_MB} MB. Nothing was changed." \
        "Diskte yeterli boş alan yok. ${PRODUCTNAME} için ${KLAUVIE_NEEDED_MB} MB gerekir. Hiçbir şey değiştirilmedi."
    ${EndIf}
  SectionEnd
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; Before anything is written, so that answering "Cancel" leaves nothing behind.
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  File "/oname=klauvie-hook.exe.new" "${TAURIDIR}\installer\staged\klauvie-hook.exe"
  ; The package of an earlier version. The current one is a resource and is copied after this.
  Delete "$INSTDIR\klauvie-bridge-*.vsix"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Windows renames a running program but does not overwrite it. An event that is being forwarded
  ; ends with the old file; the next one starts the new file at the same path.
  Delete "$INSTDIR\klauvie-hook.exe.old"
  ClearErrors
  ${If} ${FileExists} "$INSTDIR\klauvie-hook.exe"
    Rename "$INSTDIR\klauvie-hook.exe" "$INSTDIR\klauvie-hook.exe.old"
  ${EndIf}
  Rename "$INSTDIR\klauvie-hook.exe.new" "$INSTDIR\klauvie-hook.exe"
  ${If} ${Errors}
    ; Never without a forwarder, if the old one can still serve.
    ${IfNot} ${FileExists} "$INSTDIR\klauvie-hook.exe"
      Rename "$INSTDIR\klauvie-hook.exe.old" "$INSTDIR\klauvie-hook.exe"
    ${EndIf}
    Delete "$INSTDIR\klauvie-hook.exe.new"
    !insertmacro KlauvieStop "klauvie-hook.exe could not be replaced because another program holds it. Run the installer again in a moment." \
      "klauvie-hook.exe değiştirilemedi, çünkü başka bir program dosyayı kullanıyor. Biraz sonra kurulumu yeniden çalıştırın."
  ${EndIf}
  ; Forwarding takes a moment at most. A file that still stays goes with the next update.
  ${For} $KlauvieNumber 1 10
    ClearErrors
    Delete "$INSTDIR\klauvie-hook.exe.old"
    ${IfNot} ${Errors}
      ${Break}
    ${EndIf}
    Sleep 300
  ${Next}
  ClearErrors
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"

  ; The installer runs the uninstaller in place to replace a version. The hooks should then stay.
  StrCpy $KlauvieInPlace 0
  ${If} $EXEPATH == "$INSTDIR\uninstall.exe"
    StrCpy $KlauvieInPlace 1
  ${EndIf}

  ${If} $UpdateMode = 1
    StrCpy $KlauvieAnswer 0
  ${ElseIf} ${Silent}
  ${OrIf} $PassiveMode = 1
    ; Nobody to ask: a hook must not start a program that is gone.
    IntOp $KlauvieAnswer 1 - $KlauvieInPlace
  ${Else}
    StrCpy $KlauvieAnswer 0
    !insertmacro KlauvieSay "Remove ${PRODUCTNAME}'s hooks, status line and usage limits plugin from Claude Code and Codex?$\n$\nIf they stay, both would try to start a program that is no longer there. Only entries that start this installation are removed. Hooks of other tools stay as they are." \
      "${PRODUCTNAME}'nin hook'ları, durum satırı ve kullanım limiti eklentisi Claude Code ile Codex'ten kaldırılsın mı?$\n$\nKalırlarsa ikisi de artık var olmayan bir programı başlatmaya çalışır. Yalnızca bu kurulumu çalıştıran kayıtlar kaldırılır. Diğer araçların hook'larına dokunulmaz."
    ${If} $KlauvieInPlace = 1
      !insertmacro KlauvieSay "$KlauvieText$\n$\nChoose No if you are installing another version now." \
        "$KlauvieText$\n$\nŞimdi başka bir sürüm kuruyorsanız Hayır'ı seçin."
      ${If} ${Cmd} `MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$KlauvieText" IDYES`
        StrCpy $KlauvieAnswer 1
      ${EndIf}
    ${ElseIf} ${Cmd} `MessageBox MB_YESNO|MB_ICONQUESTION "$KlauvieText" IDYES`
      StrCpy $KlauvieAnswer 1
    ${EndIf}
  ${EndIf}

  ${If} $KlauvieAnswer = 1
    !insertmacro KlauvieSay "Removing hooks from Claude Code and Codex..." "Hook'lar Claude Code ve Codex'ten kaldırılıyor..."
    DetailPrint "$KlauvieText"
    !insertmacro KlauvieRun "--remove-integrations"
    IntOp $KlauvieNumber $KlauvieExitCode & ${KLAUVIE_FINISHED}
    ${If} $KlauvieNumber = 0
      !insertmacro KlauvieWarn "The hooks were not removed. If Claude Code or Codex reports a missing klauvie-hook.exe, delete the entries that name it from their settings." \
        "Hook'lar kaldırılamadı. Claude Code veya Codex klauvie-hook.exe dosyasını bulamadığını söylerse, ayarlarında bu dosyanın geçtiği kayıtları silin."
    ${Else}
      IntOp $KlauvieNumber $KlauvieExitCode & ${KLAUVIE_LEFT_CLAUDE}
      ${If} $KlauvieNumber <> 0
        !insertmacro KlauvieWarn "Some Klauvie entries are still in the Claude Code settings, because they were changed by hand or the file could not be read. Delete the entries that name klauvie-hook.exe from settings.json, and the folder skills\klauvie-limits if it is there." \
          "Claude Code ayarlarında bazı Klauvie kayıtları kaldı, çünkü elle değiştirilmişler ya da dosya okunamadı. settings.json içinde klauvie-hook.exe geçen kayıtları ve varsa skills\klauvie-limits klasörünü silin."
      ${EndIf}
      IntOp $KlauvieNumber $KlauvieExitCode & ${KLAUVIE_LEFT_CODEX}
      ${If} $KlauvieNumber <> 0
        !insertmacro KlauvieWarn "Some Klauvie entries are still in the Codex settings, because they were changed by hand or the file could not be read. Delete the entries that name klauvie-hook.exe from hooks.json." \
          "Codex ayarlarında bazı Klauvie kayıtları kaldı, çünkü elle değiştirilmişler ya da dosya okunamadı. hooks.json içinde klauvie-hook.exe geçen kayıtları silin."
      ${EndIf}
      IntOp $KlauvieNumber $KlauvieExitCode & ${KLAUVIE_LEFT_PROJECTS}
      ${If} $KlauvieNumber <> 0
        !insertmacro KlauvieWarn "Klauvie's records could not be read, so hooks inside project folders were not checked." \
          "Klauvie'nin kayıtları okunamadı. Bu yüzden proje klasörlerindeki hook'lara bakılamadı."
      ${EndIf}
      IntOp $KlauvieNumber $KlauvieExitCode & ${KLAUVIE_LEFT_BRIDGE}
      ${If} $KlauvieNumber <> 0
        !insertmacro KlauvieWarn "The Klauvie Bridge extension stays in VS Code. It does nothing without Klauvie. You can remove it in the Extensions view." \
          "Klauvie Bridge eklentisi VS Code'da kalır. Klauvie olmadan hiçbir şey yapmaz. Uzantılar görünümünden kaldırabilirsiniz."
      ${EndIf}
    ${EndIf}
  ${EndIf}

  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    !insertmacro KlauvieSay "Delete all local ${PRODUCTNAME} data for good?$\n$\n$LOCALAPPDATA\${PRODUCTNAME}\data$\n$\nThis removes your history, settings, approvals and backups. It cannot be undone." \
      "Bu bilgisayardaki bütün ${PRODUCTNAME} verileri kalıcı olarak silinsin mi?$\n$\n$LOCALAPPDATA\${PRODUCTNAME}\data$\n$\nGeçmişiniz, ayarlarınız, onaylarınız ve yedekleriniz silinir. Bu işlem geri alınamaz."
    ; A silent uninstall gets here only with /DELETEAPPDATA.
    ${If} ${Cmd} `MessageBox MB_YESNO|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "$KlauvieText" /SD IDYES IDYES`
      !insertmacro KlauvieRun "--delete-local-data"
      ${If} $KlauvieExitCode <> ${KLAUVIE_FINISHED}
        !insertmacro KlauvieWarn "Some data could not be deleted. You can delete this folder yourself: $LOCALAPPDATA\${PRODUCTNAME}" \
          "Verilerin bir kısmı silinemedi. Bu klasörü kendiniz silebilirsiniz: $LOCALAPPDATA\${PRODUCTNAME}"
      ${EndIf}
    ${Else}
      ; The template deletes the browser cache for the same check box.
      StrCpy $DeleteAppDataCheckboxState 0
    ${EndIf}
  ${EndIf}
!macroend

!macro KlauvieRun step
  ClearErrors
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" ${step}' $KlauvieExitCode
  ${If} ${Errors}
    StrCpy $KlauvieExitCode 0
  ${EndIf}
!macroend

!macro KlauvieWarn english turkish
  !insertmacro KlauvieSay "${english}" "${turkish}"
  DetailPrint "$KlauvieText"
  ${If} $PassiveMode <> 1
    MessageBox MB_ICONINFORMATION "$KlauvieText" /SD IDOK
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\klauvie-hook.exe.new"
  Delete "$INSTDIR\klauvie-hook.exe.old"
  Delete "$INSTDIR\klauvie-bridge-*.vsix"
  ${For} $KlauvieNumber 1 10
    ClearErrors
    Delete "$INSTDIR\klauvie-hook.exe"
    ${IfNot} ${Errors}
      ${Break}
    ${EndIf}
    Sleep 300
  ${Next}
  ; Both only when they are empty: never what somebody else put there.
  RMDir "$INSTDIR"
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir "$LOCALAPPDATA\${PRODUCTNAME}"
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\klauvie-hook.exe"
    !insertmacro KlauvieWarn "klauvie-hook.exe is still in use and could not be deleted. You can delete this folder later: $INSTDIR" \
      "klauvie-hook.exe hâlâ kullanımda olduğu için silinemedi. Bu klasörü daha sonra silebilirsiniz: $INSTDIR"
  ${EndIf}
!macroend
