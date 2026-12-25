<#
  Builds and signs the files of a public release. Only the owner of the updater key runs it.

  powershell -ExecutionPolicy Bypass -File release.ps1 -Voices <folder with Vie's recordings>

  The first run creates the updater's key pair, protected by a password, and writes the public key
  into tauri.conf.json. It never replaces a key. Every run builds the installer first and signs it
  afterwards, so that no build tool gets the private key or its password. Neither is ever printed,
  passed on a command line or written into the repository. docs/UPDATES.md explains the key.
#>
param(
  [Parameter(Mandatory)] [string] $Voices,
  [string] $KeyFile = (Join-Path $env:USERPROFILE 'Klauvie-Anahtar\klauvie-updater.key')
)
$ErrorActionPreference = 'Stop'
$MinPasswordLength = 12
trap {
  Write-Host "`nDurdu: $_" -ForegroundColor Red
  exit 1
}

$desktop = Split-Path $PSScriptRoot
$root = (Resolve-Path (Join-Path $desktop '..\..')).Path
$configFile = Join-Path $desktop 'src-tauri\tauri.conf.json'
$tauri = Join-Path $desktop 'node_modules\@tauri-apps\cli\tauri.js'
$releaseFiles = Join-Path $PSScriptRoot 'release-files.mjs'
$KeyFile = [IO.Path]::GetFullPath($KeyFile)
$keyFolder = Split-Path $KeyFile
$publicKeyFile = "$KeyFile.pub"

function Step($text) { Write-Host "`n== $text" -ForegroundColor Cyan }

function Invoke-Checked($failure, [scriptblock] $command) {
  & $command
  if ($LASTEXITCODE -ne 0) { throw $failure }
}

function Get-Config { [IO.File]::ReadAllText($configFile) }

function Get-ConfiguredKey { (Get-Config | ConvertFrom-Json).plugins.updater.pubkey }

# A key in a synced, shared, temporary or versioned folder would leave this computer or get lost.
function Assert-SafeKeyPlace {
  if ($KeyFile.StartsWith('\\')) { throw 'Anahtar bir ağ klasöründe duramaz.' }
  $unsafe = $root, $env:OneDrive, $env:OneDriveConsumer, $env:OneDriveCommercial, $env:TEMP, [IO.Path]::GetTempPath()
  foreach ($folder in $unsafe | Where-Object { $_ }) {
    $prefix = [IO.Path]::GetFullPath($folder).TrimEnd('\') + '\'
    if ($KeyFile.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
      throw "Anahtar bu klasörde duramaz: $folder"
    }
  }
}

function New-UpdaterKey {
  if (Get-ConfiguredKey) {
    throw "Klauvie'nin bir güncelleme anahtarı zaten var, ama özel anahtar şurada bulunamadı: $KeyFile`nYedeğini bu yola geri koy. Yeni bir anahtar üretilirse kurulu Klauvie'ler bir daha güncellenemez."
  }
  if (Test-Path $publicKeyFile) { throw "Özel anahtar yok ama açık anahtar var: $publicKeyFile" }
  Step 'Güncelleme anahtarı üretiliyor'
  Write-Host "Güçlü bir parola seç (en az $MinPasswordLength karakter) ve ÖNCE parola yöneticine kaydet."
  Write-Host 'Program parolayı iki kez soracak. Yazdıkların ekranda görünmez.'
  New-Item -ItemType Directory -Force $keyFolder | Out-Null
  $me = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
  Invoke-Checked 'Anahtar klasörünün izinleri ayarlanamadı.' {
    icacls $keyFolder /inheritance:r /grant:r "*${me}:(OI)(CI)F" | Out-Null
  }
  Invoke-Checked 'Anahtar üretilemedi.' { node $tauri signer generate -w $KeyFile }
}

# The key and its password exist in the environment only while Tauri's signer runs.
function Invoke-Signer($file, $version, [securestring] $password) {
  try {
    $env:TAURI_SIGNING_PRIVATE_KEY_PATH = $KeyFile
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Net.NetworkCredential]::new('', $password).Password
    Invoke-Checked 'İmzalanamadı. Parola yanlış olabilir.' {
      node $tauri signer sign --app-version $version $file | Out-Null
    }
  } finally {
    Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PATH, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
  }
  Invoke-Checked 'İmza doğrulanamadı.' { node $releaseFiles --signature $file $publicKeyFile $version }
}

# Finds a wrong password or a key without one before the long build.
function Read-CheckedPassword($version) {
  $password = Read-Host 'Güncelleme anahtarının parolası' -AsSecureString
  if ($password.Length -lt $MinPasswordLength) {
    throw "Parola en az $MinPasswordLength karakter olmalı. Anahtarı daha kısa bir parolayla ürettiysen ve henüz hiçbir sürüm yayımlanmadıysa $keyFolder klasörünü sil ve yeniden başla."
  }
  $probe = Join-Path $keyFolder 'imza-denemesi.txt'
  try {
    [IO.File]::WriteAllText($probe, 'Klauvie')
    Invoke-Signer $probe $version $password
  } finally {
    Remove-Item $probe, "$probe.sig" -ErrorAction SilentlyContinue
  }
  $password
}

function Set-PublicKey {
  $public = [IO.File]::ReadAllText($publicKeyFile).Trim()
  $configured = Get-ConfiguredKey
  if ($configured -ceq $public) { return }
  if ($configured) { throw "tauri.conf.json başka bir açık anahtar içeriyor. Hiçbir şey değiştirilmedi." }
  [IO.File]::WriteAllText($configFile, (Get-Config).Replace('"pubkey": ""', "`"pubkey`": `"$public`""))
  if ((Get-ConfiguredKey) -cne $public) { throw 'Açık anahtar tauri.conf.json dosyasına yazılamadı.' }
  Write-Host 'Açık anahtar tauri.conf.json dosyasına yazıldı.'
}

Assert-SafeKeyPlace
$Voices = (Resolve-Path $Voices).Path
if (-not (Test-Path $tauri)) { throw 'Önce apps\desktop ve apps\vscode-bridge klasörlerinde "npm ci" çalıştır.' }
$version = (Get-Config | ConvertFrom-Json).version
$changed = git -C $root status --porcelain | Where-Object { $_ -notlike '*apps/desktop/src-tauri/tauri.conf.json' }
if ($changed) { throw "Bu kopyada kaydedilmemiş değişiklikler var:`n$($changed -join "`n")" }

$isNew = -not (Test-Path $KeyFile)
if ($isNew) { New-UpdaterKey }
$password = Read-CheckedPassword $version
Set-PublicKey

Push-Location $desktop
try {
  Step "Klauvie $version derleniyor (birkaç dakika sürer)"
  $channel = if ($version.Contains('-')) { 'prerelease' } else { 'stable' }
  Invoke-Checked 'Paket derlenemedi.' { npm run installer -- $channel --voices $Voices }

  Step 'Paket imzalanıyor'
  $target = (cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json).target_directory
  $bundles = Join-Path $target 'release\bundle\nsis'
  $installer = Get-ChildItem $bundles -Filter '*.exe'
  Invoke-Signer $installer.FullName $version $password
  Invoke-Checked 'Yayın dosyaları birbirine uymuyor.' { node $releaseFiles $bundles --write }
} finally {
  Pop-Location
}

Step 'Hazır'
Write-Host "Yayın dosyaları: $bundles"
Write-Host 'Henüz hiçbir şey yayımlanmadı.'
if ($isNew) {
  Write-Host "`nŞİMDİ YEDEKLE:" -ForegroundColor Yellow
  Write-Host "1. $keyFolder klasörünü bir USB belleğe kopyala ve güvenli bir yerde sakla."
  Write-Host '2. Parolanın parola yöneticinde kayıtlı olduğunu kontrol et. Parolayı USB belleğe yazma.'
  Write-Host 'Anahtar veya parola kaybolursa kurulu Klauvie''ler bir daha kendiliğinden güncellenemez.'
  Write-Host 'Anahtarı ve parolayı kimseye gönderme, sohbete yapıştırma.'
}
