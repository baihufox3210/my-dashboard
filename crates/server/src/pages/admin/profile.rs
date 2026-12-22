//! Who the owner is, and what the pages say about them.

use super::{Tab, desk, picture_field};
use crate::db::content::{Site, Social};
use crate::pages::layout::View;
use baihu_core::limits;
use maud::{Html, html};

/// A Markdown text with the same help as in the editor.
fn source(name: &str, label: &str, value: &str, limit: usize, rows: u32) -> Html {
    html! {
        div.field {
            label for=(name) { (label) }
            div.source.small data-markdown { textarea id=(name) name=(name) rows=(rows) maxlength=(limit) spellcheck="false" { (value) } }
        }
    }
}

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
    desk(
        view,
        Tab::Profile,
        Tab::Profile.name(),
        html! {
            header.heading { h1 lang="ja" { (Tab::Profile.name()) } }
            form.write.profile method="post" action="/admin/profile" enctype="multipart/form-data" data-unsaved {
                p.problem role="alert" { (problem) }
                (picture_field("avatar", &site.avatar, None, "頭像"))
                label { "名字" input name="name" required value=(site.name) maxlength=(limits::NAME); }
                label { "網站名稱，改掉之後左上角的 logo 會換成一般文字" input name="site_name" required value=(site.site_name) maxlength=(limits::SITE_NAME); }
                label { "介紹，會出現在「わたし」和搜尋結果" textarea name="introduction" rows="3" maxlength=(limits::INTRODUCTION) { (site.introduction) } }
                label { "座右銘" input name="quote" value=(site.quote) maxlength=(limits::QUOTE); }
                label { "近況的標題" input name="update_title" value=(site.update_title) maxlength=(limits::UPDATE_TITLE); }
                (source("update_text", "近況", &site.update_text, limits::UPDATE_TEXT, 4))
                (source("biography", "關於我", &site.biography, limits::BIOGRAPHY, 10))
                (source("experience", "經歷", &site.experience, limits::EXPERIENCE, 10))
                label { "興趣，用逗號或頓號分開" input name="tags" value=(site.tags.join("、")); }
                fieldset.pairs data-pairs {
                    legend { "連結" }
                    @for entry in site.socials.iter().chain([&blank]) { (social(entry)) }
                }
                label { "點頭像會說的話，一行一句" textarea name="avatar_messages" rows="5" { (site.avatar_messages.join("\n")) } }
                button.button { "儲存" }
            }
        },
    )
}
