# A private copy for TokenKitty. Never change the user's shell, PATH or existing installation.
# Each `stage`, `size` and `got` line on stdout drives the progress shown in the setup window.
# $1: folder for the download, removed by TokenKitty afterwards. $2: where the CLI goes.
set -eu
# Only the tools that come with macOS. `curl -q` skips the user's .curlrc, which could turn off
# the certificate check.
PATH=/usr/bin:/bin
staging=$1
target=$2

echo 'stage manifest'
case $(uname -m) in
    arm64) arch=arm64 ;;
    *) arch=amd64 ;;
esac
mkdir -p "$staging"
manifest=$staging/manifest.json
curl -q -fsS --proto '=https' --max-time 20 -o "$manifest" \
    "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/darwin_$arch.json"
url=$(plutil -extract url raw -o - "$manifest")
sha512=$(plutil -extract sha512 raw -o - "$manifest")
case $url in
    https://storage.googleapis.com/*) ;;
    *) exit 1 ;;
esac
case $sha512 in
    '' | *[!0-9a-f]*) exit 1 ;;
esac
[ ${#sha512} -eq 128 ]

echo 'stage download'
archive=$staging/agy.tar.gz
# Gives up when nothing arrives for 30 seconds. Redirects are not followed.
curl -q -fsS --proto '=https' --connect-timeout 30 --speed-limit 1 --speed-time 30 \
    -D "$staging/headers" -o "$archive" "$url" &
download=$!
size=
while kill -0 "$download" 2>/dev/null; do
    sleep 1
    if [ -z "$size" ] && [ -f "$archive" ]; then
        size=$(awk 'tolower($1) == "content-length:" { print $2 + 0 }' "$staging/headers")
        echo "size ${size:=0}"
    fi
    [ ! -f "$archive" ] || echo "got $(stat -f %z "$archive")"
done
wait "$download"

echo 'stage verify'
[ "$(shasum -a 512 "$archive" | cut -d ' ' -f 1)" = "$sha512" ]

echo 'stage save'
tar -xzf "$archive" -C "$staging" antigravity
chmod 755 "$staging/antigravity"
mv -f "$staging/antigravity" "$target"
