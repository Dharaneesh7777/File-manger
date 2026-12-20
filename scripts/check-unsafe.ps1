<#
.SYNOPSIS
    Enforces the NEXUS FILES unsafe code policy across crates/**/*.rs and tests/**/*.rs.

.DESCRIPTION
    Scans all Rust source files under `crates/` and `tests/` for unsafe items or blocks:
      - `unsafe fn`
      - `unsafe {`
      - `unsafe impl`
      - `unsafe trait`

    Line comments (`// ...`), block comments (`/* ... */`, including nested),
    and string literals (`"..."` and raw strings `r#"..."#`) are stripped before
    scanning for the `unsafe` keyword so occurrences inside comments or strings
    do not trigger false positives.

    Rule:
      Every matching `unsafe` occurrence on line N must have a `// SAFETY:`
      comment either within +/- 5 lines of N, or within the contiguous `//`
      comment block immediately preceding line N.

    Exits with code 0 if all occurrences comply, or code 1 if any violation is
    found.
#>

[CmdletBinding()]
param(
    [string]$Root = ""
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($Root)) {
    $Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
}

function Strip-CommentsAndStrings {
    param([string]$Text)

    $len = $Text.Length
    $sb = [System.Text.StringBuilder]::new($len)
    $i = 0
    $blockDepth = 0
    $inLineComment = $false
    $inString = $false
    $inRawString = $false
    $rawHashes = 0

    while ($i -lt $len) {
        $ch = $Text[$i]

        if ($inLineComment) {
            if ($ch -eq "`n") {
                $inLineComment = $false
                [void]$sb.Append("`n")
            }
            $i++
            continue
        }

        if ($blockDepth -gt 0) {
            if ($ch -eq '/' -and ($i + 1) -lt $len -and $Text[$i + 1] -eq '*') {
                $blockDepth++
                $i += 2
                continue
            }
            if ($ch -eq '*' -and ($i + 1) -lt $len -and $Text[$i + 1] -eq '/') {
                $blockDepth--
                $i += 2
                continue
            }
            if ($ch -eq "`n") {
                [void]$sb.Append("`n")
            }
            $i++
            continue
        }

        if ($inString) {
            if ($ch -eq '\' -and ($i + 1) -lt $len) {
                if ($Text[$i + 1] -eq "`n") { [void]$sb.Append("`n") }
                $i += 2
                continue
            }
            if ($ch -eq '"') {
                $inString = $false
                [void]$sb.Append(' ')
                $i++
                continue
            }
            if ($ch -eq "`n") { [void]$sb.Append("`n") }
            $i++
            continue
        }

        if ($inRawString) {
            if ($ch -eq '"') {
                $matched = $true
                for ($h = 0; $h -lt $rawHashes; $h++) {
                    if (($i + 1 + $h) -ge $len -or $Text[$i + 1 + $h] -ne '#') {
                        $matched = $false
                        break
                    }
                }
                if ($matched) {
                    $inRawString = $false
                    [void]$sb.Append(' ')
                    $i += 1 + $rawHashes
                    continue
                }
            }
            if ($ch -eq "`n") { [void]$sb.Append("`n") }
            $i++
            continue
        }

        # Check start of line comment
        if ($ch -eq '/' -and ($i + 1) -lt $len -and $Text[$i + 1] -eq '/') {
            $inLineComment = $true
            $i += 2
            continue
        }

        # Check start of block comment
        if ($ch -eq '/' -and ($i + 1) -lt $len -and $Text[$i + 1] -eq '*') {
            $blockDepth = 1
            $i += 2
            continue
        }

        # Check start of raw string: r"..." or r#"..."#
        if ($ch -eq 'r' -and ($i + 1) -lt $len -and ($Text[$i + 1] -eq '"' -or $Text[$i + 1] -eq '#')) {
            $j = $i + 1
            while ($j -lt $len -and $Text[$j] -eq '#') { $j++ }
            if ($j -lt $len -and $Text[$j] -eq '"') {
                $inRawString = $true
                $rawHashes = $j - ($i + 1)
                $i = $j + 1
                continue
            }
        }

        # Check start of normal string
        if ($ch -eq '"') {
            $inString = $true
            $i++
            continue
        }

        [void]$sb.Append($ch)
        $i++
    }

    return $sb.ToString()
}

$scanDirs = @((Join-Path $Root "crates"), (Join-Path $Root "tests")) | Where-Object { Test-Path $_ }
if ($scanDirs.Count -eq 0) {
    Write-Error "neither crates nor tests directory found under $Root"
    exit 1
}

$files = $scanDirs | ForEach-Object { Get-ChildItem -Path $_ -Recurse -Filter "*.rs" -File }
$violations = [System.Collections.Generic.List[string]]::new()
$unsafePattern = '\bunsafe\s+(?:fn\b|\{|impl\b|trait\b)'

foreach ($file in $files) {
    $rawText = Get-Content -Path $file.FullName -Raw
    if ([string]::IsNullOrEmpty($rawText)) { continue }

    $rawLines = $rawText -split "`r?`n"
    $stripped = Strip-CommentsAndStrings -Text $rawText
    $strippedLines = $stripped -split "`r?`n"

    for ($idx = 0; $idx -lt $strippedLines.Length; $idx++) {
        if ($strippedLines[$idx] -match $unsafePattern) {
            $start = [Math]::Max(0, $idx - 5)
            $end = [Math]::Min($rawLines.Length - 1, $idx + 5)
            $hasSafety = $false
            for ($k = $start; $k -le $end; $k++) {
                if ($rawLines[$k] -match '//\s*SAFETY:') {
                    $hasSafety = $true
                    break
                }
            }
            if (-not $hasSafety) {
                $k = $idx - 1
                while ($k -ge 0 -and $rawLines[$k] -match '^\s*//') {
                    if ($rawLines[$k] -match '//\s*SAFETY:') {
                        $hasSafety = $true
                        break
                    }
                    $k--
                }
            }
            if (-not $hasSafety) {
                $relPath = $file.FullName.Substring($Root.Length).TrimStart('\', '/')
                $violations.Add("${relPath}:$($idx + 1): unsafe without '// SAFETY:'")
            }
        }
    }
}

if ($violations.Count -gt 0) {
    Write-Host "UNSAFE POLICY VIOLATIONS FOUND:" -ForegroundColor Red
    foreach ($v in $violations) {
        Write-Host "  - $v" -ForegroundColor Red
    }
    exit 1
}

Write-Host "check-unsafe: OK ($($files.Count) Rust files scanned, 0 violations)"
exit 0
