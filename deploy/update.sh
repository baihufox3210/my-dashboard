#!/usr/bin/env bash
# Brings the server to the newest version on GitHub:
#
#   bash deploy/update.sh            update
#   bash deploy/update.sh --back     go back to what ran before the last update
#   bash deploy/update.sh --restart  only restart, and give nginx its settings again
#
# Run it as the user that owns the project. It asks for sudo only to change the systemd service.
# The new program is fetched and rehearsed on a copy of the data while the site keeps running.
# If the site does not answer as it should after the switch, everything is put back as it was.
#
#   SERVICE=baihu-blog-api   systemd unit that runs the site
#   CONTAINER=my-dashboard   nginx container in front of it, or `none`
#   BUILD=1                  compile here instead of downloading what GitHub has built
set -euo pipefail

SERVICE="${SERVICE:-baihu-blog-api}"
CONTAINER="${CONTAINER:-my-dashboard}"
OVERRIDE="/etc/systemd/system/$SERVICE.service.d/50-baihu.conf"
LOCATIONS=2.3.2026060513
LOCATIONS_SHA256=9132063b8ee6030cc1652a05f9523b940076f7f44bfd254ca6e47fb2a3953475

step() { printf '\n\033[1m▶ %s\033[0m\n' "$1"; }
good() { printf '  ✓ %s\n' "$1"; }
warn() { printf '  \033[33m! %s\033[0m\n' "$1"; }
stop() {
  printf '\n\033[31m%s\033[0m\n' "$1" >&2
  exit 1
}
as_root() { if [ "$(id -u)" -eq 0 ]; then "$@"; else sudo "$@"; fi; }

# A setting as the service sees it: from its own environment, else from .env.
setting() {
  local value
  value="$(systemctl show "$SERVICE" --property=Environment --value 2>/dev/null | tr ' ' '\n' | sed -n "s/^$1=//p" | tail -n 1)"
  [ -n "$value" ] || value="$(sed -nE "s/^(export )?$1=//p" .env 2>/dev/null | tail -n 1 | sed 's/ #.*//' | tr -d "\"'\r")"
  printf '%s' "${value:-$2}"
}

# The page is read to its end before it is searched. With `curl | grep -q` grep leaves early, and
# pipefail then reports that curl could not write the rest. It gets a few chances, since a part of
# nginx goes on with its former settings for a moment.
page_has() {
  local page
  for _ in 1 2 3 4; do
    if page="$(curl -fsSL --max-time 15 "$1" 2>/dev/null)" && grep -qi -- "$2" <<<"$page"; then return 0; fi
    sleep 1
  done
  return 1
}

# Waits up to 30 seconds for an answer that contains $2.
answers() {
  local reply until=$((SECONDS + 30))
  while [ "$SECONDS" -lt "$until" ]; do
    reply="$(curl -fsS --max-time 5 "$1" 2>/dev/null || true)"
    case "$reply" in *"$2"*) return 0 ;; esac
    sleep 0.5
  done
  return 1
}

pages_work() {
  local base="$1" fine=0 map article
  if page_has "$base/" '<title'; then good "首頁"; else warn "首頁打不開"; fine=1; fi
  if page_has "$base/robots.txt" '^Sitemap:'; then good "robots.txt"; else warn "robots.txt 沒有列出網站地圖"; fine=1; fi
  if page_has "$base/sitemap.xml" '<urlset'; then good "網站地圖"; else warn "沒有網站地圖"; fine=1; fi
  map="$(curl -fsSL --max-time 15 "$base/sitemap.xml" 2>/dev/null || true)"
  if [[ "$map" =~ /blog/post/([0-9a-f]{8})[0-9a-f-]+ ]]; then
    article="${BASH_REMATCH[0]}"
    if page_has "$base$article" 'property="og:title"'; then good "文章"; else warn "文章打不開：$base$article"; fine=1; fi
    if page_has "$base/b/${article:11:8}xyz" 'property="og:title"'; then good "分享連結的預覽"; else warn "分享連結沒有預覽"; fine=1; fi
  fi
  return "$fine"
}

put_nginx() {
  if ! {
    docker cp "$1" "$CONTAINER:/etc/nginx/conf.d/default.conf" &&
      docker exec "$CONTAINER" nginx -t -q &&
      docker exec "$CONTAINER" nginx -s reload
  } >"$work/nginx.log" 2>&1; then
    cat "$work/nginx.log"
    return 1
  fi
}

# Where nginx can be reached from this machine, if it has a published port.
nginx_address() { docker port "$CONTAINER" 80/tcp 2>/dev/null | sed -nE '1s#^(0\.0\.0\.0|\[::\])#127.0.0.1#;1s#^#http://#p' || true; }

prepare() {
  local tool host
  for tool in git curl sha256sum systemctl flock tar; do
    command -v "$tool" >/dev/null || stop "找不到 $tool，請先安裝。"
  done
  [ "$(id -u)" = "$(stat -c %u .)" ] || stop "請用專案的擁有者 $(stat -c %U .) 執行，前面不要加 sudo。"
  systemctl cat "$SERVICE" >/dev/null 2>&1 || stop "找不到服務 $SERVICE。名稱不同的話：SERVICE=名稱 bash deploy/update.sh"
  if [ "$CONTAINER" != none ]; then
    docker inspect "$CONTAINER" >/dev/null 2>&1 ||
      stop "找不到 nginx 容器 $CONTAINER（docker ps 可以看名稱）。沒有用容器的話：CONTAINER=none bash deploy/update.sh"
  fi
  mkdir -p bin
  exec 9>bin/.lock
  flock -n 9 || stop "另一個更新正在進行。"
  rm -rf bin/.work-*
  work="$(mktemp -d "$PWD/bin/.work-XXXXXX")"
  as_root true || stop "需要 sudo 才能重啟服務。"

  data="$(setting DATA_DIR data)"
  host="$(setting API_HOST 127.0.0.1)"
  case "$host" in 0.0.0.0 | ::) host=127.0.0.1 ;; esac
  api="http://$host:$(setting PORT 3001)"
}

# What the service runs now: `program <file in bin>`, `node <commit>` or `none`.
running() {
  local start
  start="$(systemctl show "$SERVICE" --property=ExecStart --value)"
  case "$start" in
    *"$PWD/bin/baihu"*) if [ -L bin/baihu ]; then echo "program $(readlink bin/baihu)"; else echo none; fi ;;
    *tsx*) if [ -x node_modules/.bin/tsx ]; then echo "node $(node_commit)"; else echo none; fi ;;
    *) echo none ;;
  esac
}

# The newest commit that has the site as it was on Node.
node_commit() {
  if git cat-file -e HEAD:server/index.ts 2>/dev/null; then
    git rev-parse HEAD
  else
    git rev-parse "$(git log -1 --format=%H --diff-filter=D -- server/index.ts)^"
  fi
}

use_program() {
  ln -sfn "$1" bin/baihu.new
  mv -T bin/baihu.new bin/baihu
  as_root mkdir -p "$(dirname "$OVERRIDE")"
  as_root tee "$OVERRIDE" >/dev/null <<UNIT
# Written by deploy/update.sh. Without this file the service starts what its own ExecStart says.
[Service]
ExecStart=
ExecStart="$PWD/bin/baihu" serve
WorkingDirectory=$PWD
Environment="BAIHU_ROOT=$PWD"
NoNewPrivileges=yes
PrivateTmp=yes
ProtectSystem=full
UNIT
  as_root systemctl daemon-reload
}

set_database_aside() {
  local file
  for file in "$data"/baihu.db "$data"/baihu.db-*; do
    if [ -e "$file" ]; then
      mkdir -p "$1/replaced"
      mv "$file" "$1/replaced/"
    fi
  done
}

# Puts back what ran when the backup in $1 was made. With `all` the database too: that is for an
# update that failed, where the new one has only been in use for seconds.
put_back() {
  local kind what
  read -r kind what <"$1/before"
  as_root systemctl stop "$SERVICE"
  case "$kind" in
    program)
      if [ "$2" = all ] && [ -f "$1/baihu.db" ]; then
        set_database_aside "$1"
        cp -p "$1/baihu.db" "$data/baihu.db"
      fi
      use_program "$what"
      ;;
    node)
      set_database_aside "$1"
      [ "$(git rev-parse HEAD)" = "$what" ] || git checkout --quiet --detach "$what"
      as_root rm -f "$OVERRIDE"
      as_root systemctl daemon-reload
      ;;
  esac
  as_root systemctl start "$SERVICE"
  if [ -f "$1/nginx.conf" ]; then put_nginx "$1/nginx.conf"; fi
  case "$kind" in
    program) answers "$api/healthz" "${what#baihu-}" ;;
    node) answers "$api/api/server-status" '{' ;;
  esac
}

# shellcheck disable=SC2317,SC2329 # The trap calls it.
at_the_end() {
  local code=$?
  trap - EXIT
  trap '' INT TERM HUP
  set +e
  if [ -n "${switching:-}" ]; then
    step "沒有成功，全部還原"
    as_root journalctl -u "$SERVICE" --since "@$switching" -n 30 --no-pager -o cat
    if grep -q '^none' "$backup/before"; then
      warn "之前沒有可以退回的版本，所以留在新版。記錄：journalctl -u $SERVICE -n 50 --no-pager"
    elif put_back "$backup" all; then
      good "網站已經回到更新前的樣子"
    else
      warn "還原後也沒有回應。記錄：journalctl -u $SERVICE -n 50 --no-pager"
      warn "更新前的資料在 $PWD/$backup"
    fi
    [ "$code" -ne 0 ] || code=1
  fi
  if [ -n "${work:-}" ]; then rm -rf "$work"; fi
  exit "$code"
}

compile() {
  command -v cargo >/dev/null || stop "這台機器沒有 cargo，沒辦法自己編譯。"
  echo "  在這台機器編譯，大約要幾分鐘。"
  rm -rf target/source
  mkdir -p target/source
  git archive "$commit" | tar -x -C target/source
  (cd target/source && BAIHU_COMMIT="$short" CARGO_TARGET_DIR="$OLDPWD/target/built" cargo build --quiet --release --locked -p baihu)
  cp target/built/release/baihu "$program.part"
}

download() {
  local name=baihu-linux-x86_64 repository from
  repository="$(git remote get-url origin | sed -E 's#^.*github\.com[:/]##; s#(\.git)?/*$##')"
  from="${RELEASES:-https://github.com/$repository/releases/download}/build-$short"
  curl -fsSL --max-time 20 -o "$work/$name.sha256" "$from/$name.sha256" 2>/dev/null || return 1
  curl -fL --progress-bar --retry 3 -o "$work/$name" "$from/$name" || return 1
  (cd "$work" && sha256sum --quiet -c "$name.sha256") || stop "下載的檔案和 GitHub 上的檢查碼不同，沒有使用。"
  mv "$work/$name" "$program.part" || stop "寫不進 $PWD/bin。"
}

obtain() {
  local round
  program="bin/baihu-$short"
  if [ -x "$program" ]; then return; fi
  if [ -n "${BUILD:-}" ] || [ "$(uname -sm)" != "Linux x86_64" ]; then
    compile
  else
    for round in $(seq 0 90); do
      if download; then break; fi
      if [ "$round" = 0 ]; then
        echo "  GitHub 還沒編譯好這個版本，通常要 5 到 10 分鐘，這裡會自動等。"
        echo "  網站照常運作，也可以按 Ctrl+C，之後再執行一次。"
      elif [ "$round" = 90 ]; then
        stop "等了 15 分鐘還是沒有，請看 GitHub 的 Actions 有沒有出錯。這台機器有 Rust 的話，可以用 BUILD=1 bash deploy/update.sh 自己編譯。"
      fi
      sleep 10
    done
  fi
  chmod 755 "$program.part"
  "$program.part" version >/dev/null || stop "這個程式在這台機器上跑不起來。"
  mv "$program.part" "$program"
}

# Tells which city a visitor is from. The site also works without it.
fetch_locations() {
  local target old=node_modules/@ip-location-db/dbip-city-mmdb file
  target="$(setting GEOIP_DIR "$data/geoip")"
  if [ "$(setting GEOIP_DISABLED 0)" = 1 ]; then return; fi
  if [ -f "$target/dbip-city-ipv4.mmdb" ] && [ -f "$target/dbip-city-ipv6.mmdb" ]; then return; fi
  mkdir -p "$target"
  if [ ! -f "$old/dbip-city-ipv4.mmdb" ]; then
    old="$work/package"
    curl -fsSL --retry 3 -o "$work/locations.tgz" "https://registry.npmjs.org/@ip-location-db/dbip-city-mmdb/-/dbip-city-mmdb-$LOCATIONS.tgz" &&
      sha256sum --quiet -c <<<"$LOCATIONS_SHA256  $work/locations.tgz" &&
      tar -xzf "$work/locations.tgz" -C "$work" || return 1
  fi
  for file in dbip-city-ipv4.mmdb dbip-city-ipv6.mmdb; do
    cp "$old/$file" "$target/$file.part" && mv "$target/$file.part" "$target/$file" || return 1
  done
}

# Brings the files of the project to the new version. The program itself does not need them.
follow() {
  local file
  # `npm install` on the server tends to change these two, and the new version has neither.
  for file in package.json package-lock.json; do
    if git cat-file -e "HEAD:$file" 2>/dev/null && ! git diff --quiet HEAD -- "$file"; then
      cp "$file" "${backup:-bin}/"
      git checkout --quiet HEAD -- "$file"
    fi
  done
  if ! git symbolic-ref --quiet HEAD >/dev/null; then git checkout --quiet main || true; fi
  if ! git merge --quiet --ff-only "$commit"; then
    warn "網站是新版，但專案的檔案沒有跟上，因為這些檔案在伺服器上改過："
    git status --short --untracked-files=no
  fi
}

update() {
  git fetch --quiet origin main
  commit="$(git rev-parse FETCH_HEAD)"
  short="${commit:0:12}"
  git show "$commit:deploy/update.sh" >"$work/update.sh"
  if [ -z "${NEWEST:-}" ] && ! cmp -s "$work/update.sh" "$script"; then
    # The new version may need other steps than the one that is installed.
    mv "$work/update.sh" bin/update.sh
    NEWEST=1 exec bash bin/update.sh
  fi
  step "取得新版"
  obtain
  good "$("$program" version)"
  if [ "$(running)" = "program baihu-$short" ]; then
    good "已經是最新版"
    follow
    restart
    return
  fi
  fetch_locations || warn "拿不到訪客位置的資料庫，先不用它。"

  step "用資料的副本試跑"
  "$program" check || stop "試跑沒有成功，網站沒有任何改動。"

  step "備份、切換"
  local before
  backup="backups/$(date +%Y%m%d-%H%M%S)"
  mkdir -p "$backup"
  chmod 700 backups "$backup"
  before="$(running)"
  echo "$before" >"$backup/before"
  if [ "$CONTAINER" != none ]; then docker cp "$CONTAINER:/etc/nginx/conf.d/default.conf" "$backup/nginx.conf" >/dev/null 2>&1; fi
  switching="$(date +%s)"
  as_root systemctl stop "$SERVICE"
  if [ -f "$data/baihu.db" ]; then "$program" backup "$PWD/$backup/baihu.db" >/dev/null; fi
  if [[ "$before" == node* ]]; then
    find "$data" -maxdepth 1 -type f ! -name 'baihu.db*' -exec cp -p {} "$backup/" \;
    # What the old site has now is what counts, not an import from an earlier attempt.
    set_database_aside "$backup"
  fi
  use_program "baihu-$short"
  as_root systemctl start "$SERVICE"
  answers "$api/healthz" "$short"
  good "新版已經在跑"

  local front=""
  if [ "$CONTAINER" != none ]; then
    git show "$commit:deploy/nginx.conf" | sed "s#http://172\.17\.0\.1:3001#$api#" >bin/nginx.conf
    put_nginx bin/nginx.conf
    front="$(nginx_address)"
    if [ -n "$front" ]; then answers "$front/healthz" "$short"; fi
    good "nginx 已經指向新版"
  fi

  step "檢查網頁"
  pages_work "${front:-$api}"
  switching=""
  ln -sfn "../$backup" bin/undo

  local site old
  site="$(setting SITE_URL "")"
  if [ -n "$site" ]; then
    if answers "$site/healthz" "$short"; then good "$site"; else warn "從這台機器連不到 $site 的新版，請用瀏覽器確認。"; fi
  fi
  follow
  for old in bin/baihu-????????????; do
    if [ "$old" != "$program" ] && [ "program ${old#bin/}" != "$before" ]; then rm -f "$old"; fi
  done

  printf '\n\033[32m完成。\033[0m網站現在是 %s\n' "$("$program" version)"
  echo "更新前的資料在 $PWD/$backup"
  echo "想退回上一版：bash deploy/update.sh --back"
  if [[ "$before" == node* ]]; then
    echo "node_modules 和 dist 還留著，只有退回舊版時需要。確定不退回之後可以刪掉。"
  fi
}

back() {
  local kind what
  [ -e bin/undo/before ] || stop "沒有可以退回的版本。"
  backup="backups/$(basename "$(readlink bin/undo)")"
  read -r kind what <"$backup/before"
  case "$kind" in
    program)
      [ -x "bin/$what" ] || stop "上一版的程式已經不在了。"
      "bin/$what" check >/dev/null || stop "上一版讀不了現在的資料庫，所以沒有退回。更新前的資料庫在 $PWD/$backup/baihu.db"
      step "退回 $("bin/$what" version)"
      ;;
    node)
      [ -x node_modules/.bin/tsx ] || stop "舊版需要的 node_modules 已經不在了，沒辦法退回。"
      git checkout --quiet --detach "$what" || stop "專案裡有改過的檔案擋住了舊版，所以沒有退回，網站沒有任何改動。"
      step "退回用 Node 寫的舊版"
      echo "  在新版寫的東西不會出現在舊版。新版的資料庫會移到 $PWD/$backup/replaced"
      ;;
    *) stop "沒有可以退回的版本。" ;;
  esac
  put_back "$backup" program || stop "退回後網站沒有回應。記錄：journalctl -u $SERVICE -n 50 --no-pager"
  rm -f bin/undo
  good "已經退回。再執行一次更新就會回到新版。"
}

restart() {
  step "重新啟動"
  local now
  now="$(running)"
  as_root systemctl restart "$SERVICE"
  case "$now" in
    program*)
      answers "$api/healthz" "${now#program baihu-}" || stop "網站沒有回應。記錄：journalctl -u $SERVICE -n 50 --no-pager"
      if [ "$CONTAINER" != none ] && [ -f bin/nginx.conf ]; then put_nginx bin/nginx.conf; fi
      ;;
    *) answers "$api/api/server-status" '{' || stop "網站沒有回應。記錄：journalctl -u $SERVICE -n 50 --no-pager" ;;
  esac
  good "網站已經重新啟動"
}

main() {
  local project
  script="$(realpath "${BASH_SOURCE[0]}")"
  project="$(git -C "$(dirname "$script")" rev-parse --show-toplevel 2>/dev/null || git rev-parse --show-toplevel 2>/dev/null)" ||
    stop "請在專案的目錄裡執行。"
  cd "$project"
  trap at_the_end EXIT
  trap 'exit 130' INT TERM HUP
  case "${1:-}" in
    "" | --back | --restart) prepare ;;
    *) stop "看不懂「$1」。可以用的有 --back 和 --restart。" ;;
  esac
  case "${1:-}" in
    --back) back ;;
    --restart) restart ;;
    *) update ;;
  esac
}

# All of it has been read by now, so replacing this file while it runs does no harm.
main "$@"
exit
