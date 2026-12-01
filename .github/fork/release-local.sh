#!/usr/bin/env bash
# The fork's release made on this PC (x64, unsigned) while the fork's Actions are off:
#   bash .github/fork/release-local.sh v1.3.6-fork.10
# Run on a build branch off the fork's main. Builds, publishes the beta, then installs it here and restarts rustyfiles.
set -euo pipefail
tag=$1; v=${tag#v}
export GIT_TERMINAL_PROMPT=0 GCM_INTERACTIVE=never PATH="$PATH:$HOME/.dotnet/tools"
fork=Coffee-1over/rustyfiles
main=$(git rev-parse --short HEAD)

sed -i "0,/^version = \".*\"$/s//version = \"$v\"/" Cargo.toml
grep -q "^version = \"$v\"$" Cargo.toml
sed -i "s#pub const REPO: &str = \"https://github.com/gelenmedya/rustyfiles\";#pub const REPO: \&str = \"https://github.com/$fork\";#" crates/rf-app/src/installer.rs
grep -q "pub const REPO: &str = \"https://github.com/$fork\";" crates/rf-app/src/installer.rs
cargo build --release -p rf-app -p rf-dialog -p rf-shellguard -p rf-elevate -p rf-launcher > target/release-local.log 2>&1
echo BUILD_OK

git -c user.name=coffee-1over -c user.email= commit -qam "fork: build $tag from main $main"
git tag "$tag"
git push -q origin "refs/tags/$tag"

a=target/release
mkdir -p publish launcher/x64
cp "$a/rustyfiles.exe" "$a/directlook.exe" "$a/rustyfiles-shellguard.exe" "$a/rustyfiles-elevated.exe" "$a/rustyfiles_dialog.dll" LICENSE publish/
cp "$a/rustyfiles-launcher.exe" launcher/x64/
root=$(cygpath -m "$PWD")
T=$(gh auth token)
vpk download github --repoUrl "https://github.com/$fork" --token "$T" --pre 2>&1 | tail -1
vpk pack -u rustyfiles -v "$v" -p publish -e rustyfiles.exe --packTitle rustyfiles --packAuthors "Özer Güzel" -i crates/rf-app/assets/rustyfiles.ico -s crates/rf-app/assets/splash.gif --splashProgressColor "#ff6a1a" --signParallel 1 --signTemplate "powershell -NoProfile -ExecutionPolicy Bypass -File $root/scripts/vpk-sign.ps1 $root/launcher/x64/rustyfiles-launcher.exe {{file}}" > target/pack-local.log 2>&1
tail -1 target/pack-local.log
vpk upload github --repoUrl "https://github.com/$fork" --token "$T" --pre --releaseName "rustyfiles $v" --tag "$tag" 2>&1 | tail -1
gh release edit "$tag" -R "$fork" --draft=false --prerelease | tail -1

cfg="$APPDATA/rustyfiles"; bak="$cfg/backup-before-$v"
mkdir -p "$bak"; cp "$cfg"/*.toml "$cfg"/*.json "$bak/"
echo "BACKUP $(ls "$bak" | wc -l) files in $bak"
L="$LOCALAPPDATA/rustyfiles"
cp "Releases/rustyfiles-$v-full.nupkg" "$L/packages/"
powershell -NoProfile -Command "Get-Process rustyfiles -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 800"
"$L/Update.exe" apply --package "$L/packages/rustyfiles-$v-full.nupkg" 2>&1 | grep -E "applied|ERROR" || true
sleep 3
powershell -NoProfile -Command "Get-Process rustyfiles -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 800; Start-Process -FilePath \"\$env:LOCALAPPDATA\\rustyfiles\\current\\rustyfiles.exe\" -ArgumentList '--background'; Start-Sleep -Seconds 10; Get-CimInstance Win32_Process -Filter \"Name='rustyfiles.exe'\" | ForEach-Object { '{0} {1}' -f \$_.ProcessId, \$_.CommandLine }"
grep -o "<version>[^<]*" "$L/current/sq.version"
