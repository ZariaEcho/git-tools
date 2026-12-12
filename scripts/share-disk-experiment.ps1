param(
    [Parameter(Mandatory = $true)][string]$ShareUnc,
    [Parameter(Mandatory = $true)][ValidateSet("jia", "yi")][string]$Role,
    [Parameter(Mandatory = $true)][ValidateSet("setup", "see-old", "handover", "see-new", "prepare", "second", "conflict", "direct-edit")][string]$Phase,
    [string]$GitExe,
    [string]$ExperimentExe
)

$ErrorActionPreference = "Stop"

function Resolve-Existing([string[]]$Candidates) {
    foreach ($item in $Candidates) {
        if ($item -and (Test-Path -LiteralPath $item)) {
            return (Resolve-Path -LiteralPath $item).Path
        }
    }
    return $null
}

$git = Resolve-Existing @(
    $GitExe,
    (Join-Path $PSScriptRoot "..\src-tauri\resources\mingit\cmd\git.exe"),
    (Join-Path $env:LOCALAPPDATA "OdGit\mingit\cmd\git.exe")
)
if (-not $git) {
    throw "没有找到 MinGit。请用 -GitExe 传入 cmd\git.exe 的完整路径。"
}

$exe = Resolve-Existing @(
    $ExperimentExe,
    (Join-Path $PSScriptRoot "..\src-tauri\target\release\odgit-experiment.exe"),
    (Join-Path $PSScriptRoot "..\src-tauri\target\debug\odgit-experiment.exe")
)
if (-not $exe) {
    throw "没有找到 odgit-experiment。请先执行 cargo build --release --bin odgit-experiment。"
}

& $exe --share $ShareUnc --role $Role --phase $Phase --git $git
exit $LASTEXITCODE
