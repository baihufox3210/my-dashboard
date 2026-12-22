# 彩蛋總覽

依「怎麼找到」整理。彩蛋的程式在 `crates/eggs`，網頁打開 1.8 秒後才載入，不會拖慢看文章的人。
成就只存在訪客自己的瀏覽器（localStorage），不會上傳。
裝置開了「減少動態效果」時，會動的彩蛋改成一句話或靜止的畫面。

## 終端機

按 `` ` ``、`Ctrl/⌘ + K`，或最下面的 `>_`（成就「駭客模式」）。Tab 補完、↑↓ 找之前的指令、`Ctrl + L` 清空。

### 到處走走

| 指令 | 效果 |
| --- | --- |
| `help`、`whoami`、`ls`、`cd <頁面>`／`open`、`date`、`echo`、`history`、`clear`、`exit` | 基本指令 |
| `blog`、`read <編號>` | 列出文章、打開文章 |
| `guestbook`、`certificate` | 到留言板、到通關證書 |
| `music [play\|pause\|next\|prev]` | 控制音樂 |
| `sky [day\|night\|auto]` | 切換天色 |
| `moon` | 用字元畫出今晚的月亮 |
| `achievements` | 找到了哪些成就 |
| `fortune` | 抽一支籤 |

### 惡搞

| 指令 | 效果 | 成就 |
| --- | --- | --- |
| `sudo` | visitor is not in the sudoers file | 權限不足 |
| `rm -rf /`（也接受 `sudo`、`-fr`、`-r`、`/*`、`--no-preserve-root`） | 一路刪掉系統目錄，然後整個網站當掉黑屏，重新整理就好 | 刪庫跑路 |
| `rm`（其他寫法）、`cat flag` | 求饒、提示 flag 在登入頁 | |
| `vim`／`vi`／`nvim` | Esc 沒用，要 `:q!` 才出得來 | 逃出 vim |
| `emacs`、`nano` | 各有評語 | |
| `cargo`、`rustc` | borrow checker 生氣了（假的） | |
| `rust`、`ferris`、`rewrite it in rust` | 螃蟹走過畫面。這個網站真的用 Rust 重寫了 | Rust 傳教士 |
| `matrix` | 數位雨 | 紅藥丸 |
| `hack`、`coffee`／`brew` | 假的駭客進度條、HTTP 418 | |
| `prompt`、`show me your prompt`、`talk is cheap` | Code is cheap. Show me your prompt. 然後「洩漏」網站的假提示詞 | Show me your prompt |
| `rickroll`、`never gonna give you up` | 在新分頁打開官方 MV | Never gonna give you up |
| `padoru` | padoru 從左右下角像噴泉一樣噴到畫面中間 | PADORU PADORU |
| `恭喜發財`、`新年快樂`、`newyear` | 紅包雨，「恭喜你發財，恭喜你精彩」 | 恭喜你發財 |
| `make me a sandwich`、`sudo make me a sandwich` | xkcd 149 | |
| `42`、`answer to life…` | 42 | |

### Google 的老彩蛋

| 指令 | 效果 | 成就 |
| --- | --- | --- |
| `67`、`6-7`、`six seven` | 整頁上下左右劇烈搖晃 | 6 7 |
| `do a barrel roll` | 網站轉一圈 | Do a barrel roll |
| `askew` | 網站歪掉 | |
| `tableflip`、`unflip` | 翻桌、把桌子放回去 | |
| `thanos`／`snap` | 半個頁面化為灰燼，等一下就回來 | 無可避免 |
| `gravity` | 頁面上的東西全部掉下來 | 牛頓 |
| `blink` | 1996 年的閃爍文字 | |
| `recursion`、`anagram` | 你是不是要找… | |
| `flip a coin`／`擲硬幣`、`roll a die`／`擲骰子` | 擲硬幣、擲骰子 | |
| `loneliest number` | 1 | |
| `game of life`／`life` | Conway 的生命遊戲，用這一頁的字當起點 | 生命遊戲 |
| `dino`／`t-rex` | 狐狸跑酷。網路斷線時也會自己出現 | 離線也要玩 |
| `zerg rush`／`zerg` | 一堆 o 衝進來吃網頁，點三下消滅一隻 | Zerg Rush |
| `sus`／`impostor` | 有人被彈射出去 | sus |
| `nyan` | 拖著彩虹的狐狸 | Nyan 狐 |

### 小遊戲

| 指令 | 玩法 | 成就 |
| --- | --- | --- |
| `snake` | 方向鍵或 WASD，Esc 或 q 離開 | 貪食蛇（吃到 10 顆） |
| `hackertyper`／`hacker` | 亂按鍵盤就會打出程式碼，連按 3 次 Alt 取得權限 | ACCESS GRANTED |
| `dino` | 空白鍵、↑ 或點畫面。狐狸坐著等你開始，越跑越快，最高分會留著 | 離線也要玩 |

## 直接在頁面上打字

不用打開終端機，也不用點任何東西：

| 輸入 | 效果 | 成就 |
| --- | --- | --- |
| ↑↑↓↓←→←→BA | 狐狸和櫻花落下來 | 老玩家 |
| `fox` | 狐狸跑過畫面 | 狐狸快跑 |
| `67`、`sus`、`nyan`、`rust` | 和終端機裡的一樣 | 同上 |

## 點一點、等一等

| 操作 | 效果 | 成就 |
| --- | --- | --- |
| 連點頭像 10 次 | 頭像有反應 | 頭像粉絲 |
| 連點左上角的 logo 7 次 | 「再點 N 次即可成為開發人員」，最後打開終端機 | 開發人員模式 |
| 切到別的分頁 | 標題變成「🦊 你去哪了？快回來～」 | |
| 90 秒沒有動作（看文章時 5 分鐘） | DVD 螢幕保護程式，撞牆變色，正中角落會放煙火 | 正中角落（加分） |
| 播放音樂 | | DJ |

## 開發者工具

- 網頁原始碼開頭有一句話。`robots.txt` 裡有一隻狐狸。
- Console 輸入 `play()` 開始文字冒險，之後直接打 `look`、`north`、`south`、`east`、`west`、`take`、`give`、`inventory`、`help`，不用加括號。在竹林撿起油豆腐，帶到神社交給 baihu 就通關（成就「文字冒險家」）。

## 登入頁

登入表單後面沒有 SQL，也不會執行任何輸入。伺服器先用固定時間比對真正的帳號密碼，不符合時才看是不是彩蛋。彩蛋不會登入，也不算登入失敗，另外限制每個 IP 每分鐘 20 次。

| 輸入 | 效果 | 成就 |
| --- | --- | --- |
| SQL 注入（`' OR 1=1 --`、`admin' --`、`UNION SELECT`…） | 看到那句 SQL 本來會變成什麼樣子，以及為什麼在這裡沒用，附 xkcd 327《Exploits of a Mom》（Randall Munroe，CC BY-NC 2.5） | Bobby Tables |
| `admin` / `admin123` | 進入諷刺詐騙集團的後台 | 打詐英雄 |

想在 SQL 注入之後送出一個 flag，就建立 `data/security-flags.json`（不會進 Git）：

```json
{ "challenges": { "sqlLogin": { "enabled": true, "flag": "FLAG{換成你自己的}" } } }
```

## 詐騙集團的後台 `/panel`

- 所有資料都在瀏覽器裡隨機產生，電話號碼都有遮罩，沒有任何真實資料。
- 每個按鈕都會跳出反詐騙說明，過一陣子畫面會被 165 接管。
- 「下载受害者名单」是 Rick Roll。
- **模擬的 PHP 後門**：上傳含有 `<?php` 的檔案，會打開一個假的 shell（成就「後門專家」）。檔案只在瀏覽器裡讀取，**不會上傳、儲存或執行**，伺服器上也沒有 PHP。

## 特殊網址

| 網址 | 效果 | 成就 |
| --- | --- | --- |
| 掃描器會找的 `/wp-admin`、`/wp-login.php`、`/wp-content`、`/phpmyadmin`、`/.env`、`/.git`、`/xmlrpc.php`、`/admin.php`、`/administrator`、`/config.php`、`/cgi-bin` | 嘲諷頁。`/.env` 的「免費領取真正的 flag」是 Rick Roll | 掃描器 |
| 其他不存在的網址 | 迷路頁，並猜你想去哪裡 | 迷路了 |

## 日子到了才有

| 時間 | 效果 |
| --- | --- |
| 4 月 1 日（台灣時間） | 換成 Comic Sans，標題上下顛倒，頁尾多一句「今天寫的都是真的 🤥」 |
| 12 月 1 到 25 日 | 首頁噴 padoru |
| 農曆正月初一到十五 | 首頁下紅包雨 |
| 新莊的滿月之夜 | 成就「月圓之夜」（加分） |
| 凌晨 0 到 5 點 | 成就「夜貓子」（加分） |

首頁的效果每次造訪只出現一次，終端機的 `padoru` 和 `newyear` 隨時可以看。

## 只傳「你好」的人

在留言板或終端機只輸入「特選」「你好」這類招呼（hi、安安、在嗎、請問、學長好…）會被擋下來：

> 不要私訊我只傳個「特選」、「你好」
> 這樣真的有夠沒禮貌，免費的服務不是被拿來踐踏的！
> （外面幫別人健檢都可以收1000以上，拜託拿出你們的禮貌）

加上實際的內容就能留言。

## 成就與通關證書

共 42 個。

- 正常逛就會有：初次見面、讀者（讀完一篇文章）、書蟲（讀三篇）、有感而發（按表情）、留下足跡（留言）、探險家（逛遍首頁、文章、作品、朋友、關於）。
- 靠運氣的三個是加分，不影響通關：夜貓子、月圓之夜、正中角落。
- 找到其餘 38 個就解鎖「全成就達成」，在 `/certificate` 填上名字可以下載證書。還沒找齊時，那一頁顯示進度。

padoru 的圖由 ManaAlchemist 繪製，角色是 Fate 系列的 Nero Claudius。出處也寫在網站的「關於這個網站」。
