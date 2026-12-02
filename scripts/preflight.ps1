# DSH Nexus preflight scan.
# Proves that the files about to be committed or packed contain no credentials.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\preflight.ps1 [-Dist <output-dir>]
# NOTE: keep this file pure ASCII. Windows PowerShell 5.1 decodes BOM-less
#       non-ASCII scripts as GBK and corrupts every string literal.

param(
  [string]$Dist = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$scanRoot = if ($Dist) { $Dist } else { $root }

Write-Host "== DSH Nexus preflight scan ==" -ForegroundColor Cyan
Write-Host "root: $scanRoot"

# ---- 1. credential patterns ------------------------------------------------
$patterns = @(
  'token=[A-Za-z0-9_\-]{20,}',
  'sk-[A-Za-z0-9]{16,}',
  'OFM_GATEWAY_API_KEY\s*[:=]',
  'AKIA[0-9A-Z]{16}',
  'gh[pousr]_[A-Za-z0-9]{20,}',
  '-----BEGIN (RSA |EC |OPENSSH )?PRIVATE KEY-----',
  '\b1[3-9]\d{9}\b',
  '177\*{4,}'
)

$exts = @('*.rs','*.js','*.mjs','*.cjs','*.ts','*.json','*.toml','*.md','*.html','*.css','*.yml','*.yaml','*.ps1','*.py')

$hits = @()
foreach ($ext in $exts) {
  Get-ChildItem $scanRoot -Recurse -File -Filter $ext -Force -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -notmatch '\\target\\|\\node_modules\\|\\.git\\' } |
    ForEach-Object {
      $file = $_
      foreach ($pat in $patterns) {
        $m = Select-String -Path $file.FullName -Pattern $pat -AllMatches -ErrorAction SilentlyContinue
        if ($m) {
          foreach ($x in $m) {
            $hits += [pscustomobject]@{
              File  = $file.FullName.Replace($scanRoot, '.').Replace($root, '.')
              Line  = $x.LineNumber
              Match = $x.Matches[0].Value
            }
          }
        }
      }
    }
}

# ---- 2. paths that must never ship ----------------------------------------
# Only flag top-level runtime dirs; crate build caches under target/ are noise.
$forbiddenDirs = @('logs','run','data','target','node_modules','plugins','.git')
$badPaths = Get-ChildItem $scanRoot -Directory -Force -ErrorAction SilentlyContinue |
  Where-Object { $forbiddenDirs -contains $_.Name } |
  Select-Object -ExpandProperty FullName

$badFiles = Get-ChildItem $scanRoot -Recurse -File -Force -ErrorAction SilentlyContinue |
  Where-Object {
    $_.Name -match '\.(log|bak|backup)$' -and
    $_.FullName -notmatch '\\target\\|\\node_modules\\'
  } |
  Select-Object -ExpandProperty FullName

# ---- 3. report -------------------------------------------------------------
Write-Host ""

$allowed = @('.gitignore','preflight.ps1','README.md','THIRD-PARTY-NOTICES.md')
$blocking = @()
if ($hits) {
  $blocking = $hits | Where-Object { $allowed -notcontains (Split-Path $_.File -Leaf) }
}

if ($blocking) {
  Write-Host "FAIL: possible credential leak" -ForegroundColor Red
  $blocking | Group-Object File | ForEach-Object {
    Write-Host "  $($_.Name)" -ForegroundColor Yellow
    $_.Group | ForEach-Object { Write-Host "    L$($_.Line): $($_.Match)" -ForegroundColor DarkGray }
  }
} else {
  Write-Host "OK: no credentials found" -ForegroundColor Green
}

if ($badPaths) {
  Write-Host ""
  Write-Host "WARN: these directories exist (make sure .gitignore covers them):" -ForegroundColor Yellow
  $badPaths | ForEach-Object { Write-Host "  $($_.Replace($root,'.'))" }
}

if ($badFiles) {
  Write-Host ""
  Write-Host "WARN: these files look like runtime leftovers:" -ForegroundColor Yellow
  $badFiles | ForEach-Object { Write-Host "  $($_.Replace($root,'.'))" }
}

# ---- 4. verdict ------------------------------------------------------------
Write-Host ""
if ($blocking.Count -gt 0) {
  Write-Host "VERDICT: BLOCKED - clean up the credentials listed above." -ForegroundColor Red
  exit 1
}
Write-Host "VERDICT: OK to publish." -ForegroundColor Green
exit 0
