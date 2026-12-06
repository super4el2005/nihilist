#!/usr/bin/env bash
set -euo pipefail

candidate=$1
# nginx -T reports the included path, which can be a sites-enabled symlink.
active=$(nginx -T | awk '
  /^# configuration file / { file = $0; sub(/^# configuration file /, "", file); sub(/:$/, "", file) }
  /^[[:space:]]*upstream[[:space:]]+nihilist_market[[:space:]]*\{/ { print file }
')
case "$active" in
  *$'\n'*|'') echo "Cannot identify a unique active NIHILIST nginx site" >&2; exit 1 ;;
  /etc/nginx/sites-enabled/*|/etc/nginx/conf.d/*) ;;
  *) echo "Unexpected nginx site path: $active" >&2; exit 1 ;;
esac
target=$(realpath -e -- "$active")
if cmp -s -- "$candidate" "$target"; then exit 0; fi

# Stage on the same filesystem, outside any included *.conf glob.
stage=$(mktemp -d "$(dirname "$target")/.nihilist-nginx.XXXXXX")
trap 'rm -rf -- "$stage"' EXIT
cp -p -- "$target" "$stage/previous"
install -m 0644 -- "$candidate" "$stage/next"
mv -fT -- "$stage/next" "$target"

if nginx -t && systemctl reload nginx &&
   curl --noproxy '*' --resolve nihilist.site:443:127.0.0.1 --retry 3 --retry-all-errors --max-time 5 -fsS https://nihilist.site/health; then
  exit 0
fi

echo "Restoring previous nginx configuration" >&2
mv -fT -- "$stage/previous" "$target"
nginx -t && systemctl reload nginx
exit 1
