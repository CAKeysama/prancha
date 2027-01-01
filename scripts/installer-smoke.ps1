# Usa o instalador do Windows como uma pessoa: instala, atualiza com o aplicativo aberto, atualiza como o atualizador do
# próprio aplicativo, falha de propósito e desinstala. Os botões são achados pelo nome, como faz um leitor de tela.
# Roda no CI (ci.yml), com um executável de mentira no lugar do Prancha: NÃO rode num PC com o Prancha instalado.
# Precisa do npm ci e do Rust. As capturas ficam em -Shots.
param([string]$Shots = "instalador-telas")
$ErrorActionPreference = "Stop"
if (-not $env:CI) { throw "Só no CI: o teste instala e remove o Prancha, com os dados." }

Add-Type -AssemblyName System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out Rect r, int s);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, IntPtr e);
}
'@
[Win]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null

$root = Split-Path $PSScriptRoot
$app = Join-Path $root "apps/desktop"
$target = Join-Path $env:RUNNER_TEMP "instalador"
$Shots = (New-Item -ItemType Directory -Force $Shots).FullName
New-Item -ItemType Directory -Force "$target/release" | Out-Null
$install = "$env:LOCALAPPDATA\Prancha"
$exe = "$install\prancha.exe"
$data = "$env:APPDATA\app.prancha.desktop"
$shortcut = "$([Environment]::GetFolderPath('Desktop'))\Prancha.lnk"
$uninstall = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Prancha"
$theme = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
$opened = Join-Path $env:TEMP "prancha-aberto.txt"

function Check($ok, $what) {
  if (-not $ok) {
    Shot "falha"
    # O que estava na tela: as janelas e, na do instalador, os nomes que o leitor de tela acharia.
    $all = [System.Windows.Automation.Condition]::TrueCondition
    $ui::RootElement.FindAll("Children", $all) | ForEach-Object { Write-Host "janela: '$($_.Current.Name)' $($_.Current.ClassName)" }
    $window = Window
    if ($window) { $window.FindAll("Descendants", $all) | ForEach-Object { Write-Host "  '$($_.Current.Name)' $($_.Current.ClassName)" } }
    throw "FALHOU: $what"
  }
  Write-Host "ok  $what"
}

# --- Os dois instaladores, com um executável que só fica aberto e anota os argumentos ---
Set-Content "$target/prancha.rs" @'
#![windows_subsystem = "windows"]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::fs::write(std::env::temp_dir().join("prancha-aberto.txt"), args.join(" ")).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(600));
}
'@
rustc -O "$target/prancha.rs" -o "$target/falso.exe"
if ($LASTEXITCODE) { throw "rustc" }
# Um peso perto do real (dados que não comprimem), para o progresso aparecer.
$bytes = New-Object byte[] 25000000
(New-Object Random 1).NextBytes($bytes)
$stream = [IO.File]::Open("$target/falso.exe", "Append"); $stream.Write($bytes, 0, $bytes.Length); $stream.Close()

$env:CARGO_TARGET_DIR = $target
$setup = @{}
foreach ($version in "9.8.0", "9.8.1") {
  Copy-Item "$target/falso.exe" "$target/release/prancha.exe" -Force
  Set-Content "$target/config.json" "{`"version`":`"$version`",`"bundle`":{`"createUpdaterArtifacts`":false}}"
  Push-Location $app
  npx tauri bundle --bundles nsis --config "$target/config.json"
  if ($LASTEXITCODE) { throw "tauri bundle $version" }
  Pop-Location
  $setup[$version] = "$target/release/bundle/nsis/Prancha_${version}_x64-setup.exe"
}

# --- A janela ---
$ui = [System.Windows.Automation.AutomationElement]
function Window {
  $class = New-Object System.Windows.Automation.PropertyCondition($ui::ClassNameProperty, "#32770")
  $name = New-Object System.Windows.Automation.PropertyCondition($ui::NameProperty, "Prancha")
  $ui::RootElement.FindFirst("Children", (New-Object System.Windows.Automation.AndCondition($class, $name)))
}
function Find($label) {
  $window = Window
  if (-not $window) { return $null }
  $window.FindFirst("Descendants", (New-Object System.Windows.Automation.PropertyCondition($ui::NameProperty, $label)))
}
function Wait($label, $seconds = 30) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) {
    try { $found = Find $label; if ($found) { return $found } } catch {}
    Start-Sleep -Milliseconds 50
  }
  Check $false "esperar por '$label'"
}
function Click($x, $y) {
  [Win]::SetForegroundWindow([IntPtr](Window).Current.NativeWindowHandle) | Out-Null
  [Win]::SetCursorPos($x, $y) | Out-Null
  Start-Sleep -Milliseconds 150
  [Win]::mouse_event(2, 0, 0, 0, [IntPtr]0)
  Start-Sleep -Milliseconds 60
  [Win]::mouse_event(4, 0, 0, 0, [IntPtr]0)
}
function Press($label) {
  $button = Wait $label
  Start-Sleep -Milliseconds 300
  $r = $button.Current.BoundingRectangle
  Click ($r.X + $r.Width / 2) ($r.Y + $r.Height / 2)
}
function PressX {
  $r = (Window).Current.BoundingRectangle
  Click ($r.Right - 28) ($r.Top + 16)
}
function WaitClosed {
  for ($i = 0; $i -lt 100; $i++) { if (-not (Window)) { return }; Start-Sleep -Milliseconds 100 }
  Check $false "a janela fechar"
}
function Shot($name) {
  $window = Window
  if (-not $window) { return }
  $handle = [IntPtr]$window.Current.NativeWindowHandle
  [Win]::SetForegroundWindow($handle) | Out-Null
  [Win]::SetCursorPos(0, 0) | Out-Null
  Start-Sleep -Milliseconds 400
  $r = New-Object Win+Rect
  [Win]::DwmGetWindowAttribute($handle, 9, [ref]$r, 16) | Out-Null
  $bitmap = New-Object Drawing.Bitmap(($r.R - $r.L), ($r.B - $r.T))
  $graphics = [Drawing.Graphics]::FromImage($bitmap)
  $graphics.CopyFromScreen($r.L, $r.T, 0, 0, $bitmap.Size)
  $bitmap.Save("$Shots\$name.png")
  $graphics.Dispose(); $bitmap.Dispose()
}
function Version { (Get-ItemProperty $uninstall).DisplayVersion }
function Running { @(Get-Process prancha -ErrorAction SilentlyContinue).Count }

# --- Tema claro, só para ver ---
New-Item -Force $theme | Out-Null
Set-ItemProperty $theme AppsUseLightTheme 1 -Type DWord
$p = Start-Process $setup["9.8.0"] -PassThru
Wait "Versão 9.8.0" | Out-Null
Shot "claro-instalar"
$p.Kill(); $p.WaitForExit()

# --- Instala do zero ---
Set-ItemProperty $theme AppsUseLightTheme 0 -Type DWord
$p = Start-Process $setup["9.8.0"] -PassThru
Wait "Versão 9.8.0" | Out-Null
Check (Find "Pasta de instalação") "o botão de pasta tem nome"
Shot "instalar"
Press "Atalho na área de trabalho, marcado"
Wait "Atalho na área de trabalho, desmarcado" | Out-Null
Press "Atalho na área de trabalho, desmarcado"
Press "Instalar"
Wait "Instalando" | Out-Null
Shot "instalando"
Wait "Instalado" | Out-Null
Shot "instalado"
Check ((Version) -eq "9.8.0") "versão registrada"
Check (Test-Path $shortcut) "atalho na área de trabalho"
Check (Test-Path "$([Environment]::GetFolderPath('Programs'))\Prancha.lnk") "atalho no menu Iniciar"
Press "Abrir"
WaitClosed
$p.WaitForExit()
Check ($p.ExitCode -eq 0) "código de saída 0"
Start-Sleep 1
Check ((Running) -eq 1) "Abrir abre o aplicativo"

# --- Atualiza com o aplicativo aberto ---
Start-Process $setup["9.8.1"]
Wait "9.8.0 para 9.8.1" | Out-Null
Shot "atualizar"
Press "Atualizar"
Wait "O Prancha está aberto" | Out-Null
Shot "aberto"
Press "Fechar e continuar"
Wait "Atualizado" | Out-Null
Shot "atualizado"
Check ((Version) -eq "9.8.1") "versão atualizada"
Check ((Running) -eq 0) "fechou o aplicativo"
PressX
WaitClosed
Check ((Running) -eq 0) "o X fecha sem abrir o aplicativo"

# --- Quem está na última versão oficial e atualiza pelo aplicativo ---
# O instalador oficial de verdade, com a janela antiga, seguido deste com os argumentos do atualizador do Tauri.
Start-Process "$install\uninstall.exe" "/S" -Wait
for ($i = 0; (Test-Path $exe) -and $i -lt 50; $i++) { Start-Sleep -Milliseconds 200 }
Start-Sleep 1
$release = Invoke-RestMethod "https://api.github.com/repos/CAKeysama/prancha/releases/latest" -Headers @{ Authorization = "Bearer $env:GITHUB_TOKEN" }
$asset = $release.assets | Where-Object name -Like "*_x64-setup.exe"
Invoke-WebRequest $asset.browser_download_url -OutFile "$target/oficial.exe"
$p = Start-Process "$target/oficial.exe" "/S" -PassThru -Wait
Check ($p.ExitCode -eq 0) "instala a oficial $($release.tag_name)"
Check ((Version) -eq $release.tag_name.TrimStart("v")) "versão oficial registrada"
New-Item -ItemType Directory -Force $data | Out-Null
Set-Content "$data\biblioteca-teste.txt" "fica"
Remove-Item $opened -ErrorAction SilentlyContinue
$p = Start-Process $setup["9.8.1"] "/P /R /UPDATE /ARGS --teste" -PassThru
Wait "Atualizando" | Out-Null
Shot "atualizando-pelo-app"
$p.WaitForExit(60000) | Out-Null
Check ($p.ExitCode -eq 0) "atualiza pelo aplicativo, sem perguntas"
Start-Sleep 2
Check ((Version) -eq "9.8.1") "versão nova registrada"
Check ((Running) -eq 1) "reabriu sozinho"
Check ((Get-Content $opened) -match "--teste") "com os argumentos"
Check (Test-Path $shortcut) "o atalho continua"
Check (Test-Path "$data\biblioteca-teste.txt") "os dados continuam"
Get-Process prancha | Stop-Process -Force
Start-Sleep 1

# --- Sem janela ---
$p = Start-Process $setup["9.8.1"] "/S" -PassThru -Wait
Check ($p.ExitCode -eq 0) "instalação silenciosa"

# --- Falha: uma pasta no lugar do executável ---
Remove-Item $exe; New-Item -ItemType Directory $exe | Out-Null
$p = Start-Process $setup["9.8.1"] "/S" -PassThru -Wait
Check ($p.ExitCode -eq 2) "falha silenciosa sai com 2"
$p = Start-Process $setup["9.8.1"] -PassThru
Press "Reinstalar"
Wait "Não deu para gravar os arquivos" | Out-Null
Shot "falha-ao-gravar"
Remove-Item $exe -Recurse
Press "Tentar de novo"
$p.WaitForExit()
Check ($p.ExitCode -eq 2) "falha sai com 2"
Press "Reinstalar"
Press "Abrir"
WaitClosed
Check (Test-Path $exe -PathType Leaf) "tentar de novo instala"

# --- Desinstala, pela tela de quem já tem a versão ---
New-Item -ItemType Directory -Force $data | Out-Null
Start-Process $setup["9.8.1"]
Wait "Versão 9.8.1 já instalada" | Out-Null
Shot "reinstalar"
Press "Desinstalar"
Press "Apagar biblioteca, downloads e progresso, desmarcado"
Wait "Apagar biblioteca, downloads e progresso, marcado" | Out-Null
Shot "desinstalar"
Press "Desinstalar"
Press "Fechar e desinstalar"
Wait "Desinstalado" | Out-Null
Shot "desinstalado"
Press "Fechar"
WaitClosed
Check (-not (Test-Path $install)) "pasta removida"
Check (-not (Test-Path $shortcut)) "atalho removido"
Check (-not (Test-Path $uninstall)) "registro removido"
Check (-not (Test-Path $data)) "dados removidos, como pedido"
Write-Host "Tudo certo."
