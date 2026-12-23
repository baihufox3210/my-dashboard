//! Who the owner is, and the page about them. That is code, and next to it is the page it makes, as
//! in the editor.

use super::{Tab, notice, picture_field, tabs};
use crate::db::content::{Site, Social};
use crate::pages::layout::{Head, Raw, Section, View, page};
use baihu_core::limits;
use maud::{Html, html};

fn social(entry: &Social) -> Html {
    html! {
        p.pair {
            input name="social_name" value=(entry.name) maxlength=(limits::SOCIAL_NAME) placeholder="名稱" aria-label="名稱";
            input name="social_url" value=(entry.url) maxlength=(limits::URL) placeholder="https:// 或 mailto:" aria-label="網址" inputmode="url";
        }
    }
}

pub fn profile(view: &View, site: &Site, problem: &str) -> Html {
    let blank = Social::default();
    let story = view.library.introduction(site.story(), &view.app.config.site_url);
    page(
        view,
        &Head::hidden(view, "個人資料", Section::Admin),
        html! {
            (tabs(Tab::Profile, false))
            form.editor method="post" action="/admin/profile" enctype="multipart/form-data" data-introduction autocomplete="off" {
                aside.side {
                    div.commands {
                        a.back href="/admin" { "回" (Tab::Overview.label()) }
                        p.state role="status" { (notice(&view.visitor.address).unwrap_or_default()) }
                        span.views hidden { button type="button" data-show="write" aria-pressed="true" { "寫" } button type="button" data-show="read" aria-pressed="false" { "看" } }
                        button.button { "儲存" }
                    }
                    div.particulars {
                        div.write {
                            (picture_field("avatar", &site.avatar, None, "頭像"))
                            label { "名字" input name="name" required value=(site.name) maxlength=(limits::NAME); }
                            label { "座右銘" input name="quote" value=(site.quote) maxlength=(limits::QUOTE); }
                            fieldset.pairs data-pairs {
                                legend { "連結" }
                                @for entry in site.socials.iter().chain([&blank]) { (social(entry)) }
                            }
                            fieldset.group {
                                legend { "首頁第二頁" }
                                label { "一句介紹，也會出現在搜尋結果" textarea name="introduction" rows="3" maxlength=(limits::INTRODUCTION) { (site.introduction) } }
                                label { "標籤，用逗號或頓號分開" input name="tags" value=(site.tags.join("、")); }
                                label { "近況的標題" input name="update_title" value=(site.update_title) maxlength=(limits::UPDATE_TITLE); }
                                label { "近況" textarea name="update_text" rows="3" maxlength=(limits::UPDATE_TEXT) { (site.update_text) } }
                            }
                            label { "點頭像會說的話，一行一句" textarea name="avatar_messages" rows="5" { (site.avatar_messages.join("\n")) } }
                            label { "網站名稱，改掉之後左上角的 logo 會換成一般文字" input name="site_name" required value=(site.site_name) maxlength=(limits::SITE_NAME); }
                        }
                    }
                }
                div.stage {
                    h1.quiet { "個人資料" }
                    p.problem role="alert" { (problem) }
                    div.source data-markdown="introduction" {
                        textarea name="story" aria-label="自我介紹的代碼" rows="40" maxlength=(limits::STORY) spellcheck="false" placeholder="# 一句介紹自己的話" { (site.story()) }
                    }
                    p.hint.meta { "跟 GitHub 的 README 一樣用 Markdown 和 HTML 寫，輸入 " code { "/" } " 可以加終端機、專案和 GitHub 數據。" }
                }
                div.more.story data-preview { (Raw(&story.html())) }
            }
            @for (login, figures) in &view.library.accounts { template data-github=(login) { (Raw(figures)) } }
        },
    )
}
