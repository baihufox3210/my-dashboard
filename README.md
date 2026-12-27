# baihu 的網站

[baihu-tw.com](https://baihu-tw.com) 的原始碼：文章、作品、朋友、留言板、音樂、後台，還有一堆彩蛋。
從伺服器、資料庫到瀏覽器裡跑的程式都是 Rust，編譯出來只有一個執行檔，放上去就能跑。

整個畫面是新莊此刻的天空，用兩三塊顏色鋪滿：左邊是地平線，說明這是哪一頁；中間是內容；右邊是天頂，首頁在那裡掛著今晚真正的月相。
依太陽的高度分成黎明、白天、黃昏、夜晚四種顏色，訪客也可以自己選白天或夜晚。首頁分三頁：頭像、介紹、文章，滾一下或滑一下換一頁；手機上的「わたし」也是，先頭像，再來是介紹。

天空可以換成自己的桌布，電腦和手機各一張，在後台的「桌布」設定。網站會從圖片取色，照圖片的明暗和花的程度決定每塊顏色透出多少，讓字在任何圖片上都讀得清楚；天黑了，桌布也跟著暗下來。

## 在自己的電腦上跑

需要 [rustup](https://rustup.rs)，工具鏈的版本和 wasm 的支援會依 `rust-toolchain.toml` 自動裝好。不需要 Node。

```bash
cp .env.example .env   # 至少填上 ADMIN_USERNAME 和 ADMIN_PASSWORD
cargo run
```

打開 <http://127.0.0.1:3001>，後台在 `/login`。`.env` 不會進 Git。

| 指令 | 做什麼 |
| --- | --- |
| `cargo run` | 啟動網站 |
| `cargo run -- check` | 用資料的副本把啟動的每一步試一遍，不改動任何東西 |
| `cargo run -- backup [檔案]` | 備份資料庫，網站開著也可以 |
| `cargo run -- import` | 匯入舊版的 JSON 和 `analytics.sqlite`。第一次啟動時會自動做 |
| `cargo test -p baihu -p baihu-core -p baihu-studio -p baihu-eggs` | 測試 |
| `cargo clippy --workspace --exclude baihu-site --exclude baihu-dom --all-targets` | 檢查伺服器 |
| `cargo clippy --target wasm32-unknown-unknown -p baihu-dom -p baihu-site -p baihu-studio -p baihu-eggs` | 檢查瀏覽器裡的程式 |

## 怎麼組成的

| 目錄 | 內容 |
| --- | --- |
| `crates/core` | 兩邊共用、不碰任何外部東西的部分：Markdown、自我介紹的代碼、天色、從圖片取色、月相與日出日落、農曆、封面裁切、成就 |
| `crates/server` | 網站本身。axum 處理請求，maud 產生網頁，SQLite 存資料 |
| `crates/site` | 公開頁面的互動：黑底的開場、換頁不中斷音樂、播放器、一次翻一頁的首頁和手機上的「わたし」、終端機打字、搜尋、按表情、留言 |
| `crates/studio` | 後台和編輯器：`/` 選單、選字格式列、行號、即時預覽、上傳與裁切 |
| `crates/eggs` | 彩蛋，網頁打開之後才載入。清單在 [EASTER_EGGS.md](EASTER_EGGS.md) |
| `crates/dom` | 上面三個共用的瀏覽器小工具 |

`crates/server/build.rs` 會把 `site`、`studio`、`eggs` 編成 WebAssembly、壓縮，連同樣式、字型、圖片一起放進執行檔。

幾個決定：

- **網頁在伺服器上就是完整的。** 沒有 JavaScript 也能看文章、留言、搜尋，WebAssembly 只負責讓它更順。
- **公開內容整份放在記憶體。** 後台一存檔就換上新的一份，看文章不用查資料庫。
- **書籤是裝文章的封面。** 後台勾選要放進去的文章、拖動排順序，在「文章」列表排在最前面，點進去再列出裡面的文章。只記文章的編號，還沒發布的不會露出來。
- **寫入只有一條路。** SQLite 開 WAL，一個連線寫、幾個連線讀，每次寫入都是一個交易。
- **訪客送來的東西都當成有問題的。** 內容安全政策不允許外部和行內的程式；表單檢查來源；登入、留言、按表情、搜尋都有次數限制；上傳看檔案內容而不是副檔名，圖片會重新編碼。

## 自我介紹

「わたし」在後台的「個人資料」用代碼寫，跟 GitHub 個人頁的 README 一樣是 Markdown 和 HTML，旁邊就是排好的樣子。
寫法決定版面，網站不會多加字。首頁第二頁的那句話、標籤和近況是另外的欄位，也在「個人資料」。

| 寫法 | 變成 |
| --- | --- |
| 第一個 `# 一句話` | 最大的那句話 |
| 一行 `#Rust #Linux` | 主題 |
| ```` ```console ```` | 一張終端機卡片，`$` 開頭的那行會像有人在打字 |
| 沒有標題列的 `\| 平台 \| Linux \|` | 連在一起的幾列是一張卡片，左邊名稱、右邊內容 |
| `### [名稱](https://…)`，下面寫說明和一行 `` `Rust` `SQLite` `` | 一個專案一張卡片，整張都能點 |
| ```` ```github ```` 裡面寫帳號 | 兩張卡片：過去一年的貢獻和每天的忙碌程度、語言比例 |
| 其他文字 | 一張卡片，遇到上面這些或 `---` 就換下一張 |
| `## 標題` | 標題，在後面那些卡片的上方 |
| `<!-- … -->` | 只有自己在後台看得到 |

GitHub 的數據讀自 `帳號/帳號` 這個公開倉庫裡 `charts` 資料夾的 `overview.svg`、`languages.svg`、`snake.svg`，每三個小時看一次有沒有更新，不需要金鑰。
HTML 裡的程式和表單不會放到網頁上。圖片要先上傳，直接貼上、拖進來或用 `/` 選單都可以；網站不載入外部的圖片。

## 設定

寫在 `.env`，或用環境變數（優先）。

| 名稱 | 預設 | 說明 |
| --- | --- | --- |
| `ADMIN_USERNAME`、`ADMIN_PASSWORD` | 必填 | 帳號不能是 `admin`，密碼至少 8 個字，否則不會啟動 |
| `SITE_URL` | 依請求推算 | 公開網址，例如 `https://baihu-tw.com`。分享預覽、RSS、網站地圖會用到 |
| `API_HOST`、`PORT` | `127.0.0.1`、`3001` | 在哪裡提供服務 |
| `TRUSTED_PROXY_IP` | 只有本機 | 可以相信它說的訪客 IP 的代理，位址或 CIDR，用逗號分隔 |
| `SITE_START_DATE` | 啟動時 | 網站開始的日子，「關於這個網站」和後台會算天數 |
| `ANALYTICS_EVENT_RETENTION_DAYS` | `90` | 逐筆造訪（含 IP）留幾天，1 到 365 |
| `DATA_DIR`、`UPLOADS_DIR`、`GEOIP_DIR` | `data`、`public/uploads`、`data/geoip` | 資料放哪裡 |
| `GEOIP_DISABLED` | | 設成 `1` 就不查訪客的城市 |
| `GITHUB_CLIENT_ID`、`GITHUB_CLIENT_SECRET` | | 讓訪客用 GitHub 登入再留言，留言會顯示他的 GitHub 名字和頭像。到 GitHub 的 [Developer settings](https://github.com/settings/developers) 建一個 OAuth App，Authorization callback URL 填 `SITE_URL` 加上 `/guestbook/github/back`。用 GitHub App 也可以，但一定要公開（建立時選 Any account，之後是 Advanced 裡的 Make public）：私人的只有你自己能登入，別人會看到 GitHub 的 404。沒設定的話所有留言都是匿名 |
| `BAIHU_LOG` | `info` | 記錄的詳細程度 |

## 資料

- `data/baihu.db`：所有內容、留言、流量。每天自動備份到 `data/backups`，留 14 份；後台的「系統」也能立刻備份和下載。
- `public/uploads`：上傳的檔案。一個星期沒有用到的會移到 `data/trash`，再過 30 天才刪除。從舊版帶過來的檔案不會動。
- `data/geoip`：查訪客城市用的 [DB-IP City Lite](https://db-ip.com/db/download/ip-to-city-lite)（CC BY 4.0），更新腳本會放好。
- `data/*.json`、`data/analytics.sqlite`：舊版的資料。新版只在第一次啟動時讀一次，不會改動。

以上除了 `data/` 裡原本就在 Git 的三個 JSON，都不會進 Git。

## 更新伺服器

```bash
cd /data/projects/my-dashboard
bash deploy/update.sh
```

合併到 `main` 之後，GitHub Actions 會測試並編譯好執行檔，這個腳本負責把它換上去：

1. 下載這個版本的執行檔並核對檢查碼。還沒編譯好就等它。
2. 用資料的副本試跑。到這裡為止網站照常運作，失敗也不影響。
3. 備份資料，切換到新版，更新 nginx，實際打開首頁、文章、分享連結、網站地圖。
4. 任何一步不對，就把程式、資料庫、nginx 全部還原。

| | |
| --- | --- |
| `bash deploy/update.sh --back` | 退回上一次更新之前的版本 |
| `bash deploy/update.sh --restart` | 只重新啟動，順便把 nginx 的設定放回去（重建過容器時用） |
| `BUILD=1 bash deploy/update.sh` | 不下載，在伺服器上自己編譯 |

服務或容器的名稱不同時，用 `SERVICE=…`、`CONTAINER=…` 指定；沒有用 nginx 容器就 `CONTAINER=none`。
記錄在 `journalctl -u baihu-blog-api`，`/healthz` 會回報正在跑的版本。

### 從用 Node 寫的舊版換過來

第一次不要用 `npm run deploy`，改用這一行。它會自動匯入舊資料，之後就用上面的方式更新：

```bash
cd /data/projects/my-dashboard && git fetch origin main && git show FETCH_HEAD:deploy/update.sh > /tmp/baihu-update.sh && bash /tmp/baihu-update.sh
```

### 裝在一台新的機器

把專案 clone 下來、寫好 `.env`，建立 `/etc/systemd/system/baihu-blog-api.service`：

```ini
[Unit]
Description=baihu
After=network-online.target

[Service]
User=你的使用者
WorkingDirectory=/data/projects/my-dashboard
ExecStart=/data/projects/my-dashboard/bin/baihu serve
Restart=always

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload && sudo systemctl enable baihu-blog-api
docker run -d --name my-dashboard --restart unless-stopped -p 8081:80 nginx:alpine
bash deploy/update.sh
```

`deploy/nginx.conf` 把所有請求轉給 `API_HOST:PORT`，所以在容器裡的 nginx 要連得到那個位址（例如 Docker 的 `172.17.0.1`），`TRUSTED_PROXY_IP` 填容器的 IP。

## 用了別人的東西

- [仙人掌明體](https://github.com/MoonlitOwen/CactusSerif)：標題用的字，SIL Open Font License 1.1。
- 月面影像來自美國地質調查局 Astrogeology 與 Clementine 任務，公有領域。
- [IP Geolocation by DB-IP](https://db-ip.com)，CC BY 4.0。
- 台灣鄉鎮市區界線來自內政部，經 [taiwan-atlas](https://github.com/dkaoster/taiwan-atlas) 整理，MIT。
- xkcd 327 [Exploits of a Mom](https://xkcd.com/327/)，CC BY-NC 2.5。
- padoru 的圖由 ManaAlchemist 繪製，角色是 Fate 系列的 Nero Claudius。

## 授權

程式碼以 [MIT](LICENSE) 授權。上面列的字型、影像和資料不在其內，各自照原本的授權使用。
