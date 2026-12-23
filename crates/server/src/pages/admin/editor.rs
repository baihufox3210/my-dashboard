//! The editor for articles and projects: the settings on the left plane, the text in the middle
//! and how it will look on the right. Without scripts it is a long form; `studio` adds line
//! numbers, the menus, the live preview and saving while writing.

use super::{Tab, confirm, moment, picture_field, tabs};
use crate::db::posts::{Fields, Kind};
use crate::pages::layout::{Head, Raw, Section, View, page};
use baihu_core::limits;
use baihu_core::text::stats;
use maud::{Html, html};

pub struct Editing {
    pub id: String,
    pub kind: Kind,
    pub fields: Fields,
    /// Whether some version of it is online.
    pub published: bool,
    /// When the draft was saved, if there is one.
    pub drafted: Option<i64>,
    /// Changes whenever the draft or the published version does, so an old tab cannot undo the
    /// work of a newer one.
    pub version: String,
    pub revisions: usize,
    pub problem: String,
    /// Set when the text was changed somewhere else while this page was open.
    pub conflict: bool,
}

fn state(editing: &Editing, now: i64) -> Html {
    html! {
        @match (editing.published, editing.drafted) {
            (true, Some(at)) => { "已發布，有沒發布的修改，存於" (moment(at, now)) }
            (true, None) => "已發布",
            (false, Some(at)) => { "草稿，存於" (moment(at, now)) }
            (false, None) => { "新的" (editing.kind.label()) }
        }
    }
}

pub fn editor(view: &View, editing: &Editing) -> Html {
    let f = &editing.fields;
    let library = &view.library;
    let article = editing.kind == Kind::Article;
    let title = format!("{}{}", if f.title.is_empty() { "新的" } else { "編輯" }, editing.kind.label());
    let mut head = Head::hidden(view, &title, Section::Admin);
    if !f.title.is_empty() {
        head.title = format!("編輯「{}」", f.title);
    }
    let rendered = library.render(&f.body, &view.app.config.site_url).html;
    let words = stats(&baihu_core::markdown::plain(&f.body));
    page(
        view,
        &head,
        html! {
            // The plane on the left is for the settings of the text here.
            (tabs(Tab::Posts, false))
            form.editor method="post" action=(format!("/admin/edit/{}", editing.id)) enctype="multipart/form-data" data-editor=(editing.id) data-published[editing.published] autocomplete="off" {
                aside.side {
                    input type="hidden" name="kind" value=(editing.kind.key());
                    input type="hidden" name="version" value=(editing.version);
                    @if editing.conflict { input type="hidden" name="force" value="1"; }
                    div.commands {
                        a.back href="/admin/posts" { "回" (Tab::Posts.label()) }
                        p.state role="status" { (state(editing, view.now)) }
                        p.meta data-words { (words.words) " 字，約 " (words.minutes) " 分鐘" }
                        span.views hidden { button type="button" data-show="write" aria-pressed="true" { "寫" } button type="button" data-show="read" aria-pressed="false" { "看" } }
                        button.button name="do" value="publish" { (if editing.published { "更新" } else { "發布" }) }
                        button name="do" value="save" { "存草稿" }
                    }
                    div.particulars {
                        div.write {
                            label { "分類" input name="category" value=(f.category) maxlength=(limits::CATEGORY) list="categories"; }
                            datalist #categories { @for (name, _) in library.categories(editing.kind) { option value=(name) {} } }
                            label { "標籤，用逗號或頓號分開" input name="tags" value=(f.tags.join("、")) list="tags"; }
                            label { (if article { "相關連結" } else { "作品的網址" }) input type="url" name="link" value=(f.link) maxlength=(limits::URL) placeholder="https://"; }
                            div.document data-document {
                                input type="hidden" name="document" value=(f.document);
                                label { "附上 PDF" input type="file" name="document_file" accept="application/pdf"; }
                                p.meta data-attached hidden[f.document.is_empty()] {
                                    a href=(f.document) target="_blank" { "看附上的檔案" }
                                    label.drop { input type="checkbox" name="document_remove" value="1"; span { "拿掉" } }
                                }
                            }
                            label { "PDF 的名稱" input name="document_name" value=(f.document_name) maxlength=(limits::TITLE); }
                            label { "搜尋結果的標題，不寫就用文章標題" input name="seo_title" value=(f.seo_title) maxlength=(limits::SEO_TITLE); }
                            label { "搜尋結果的描述，不寫就用摘要" textarea name="seo_description" rows="3" maxlength=(limits::SEO_DESCRIPTION) { (f.seo_description) } }
                        }
                        div.endings {
                            @if editing.revisions > 0 { p { a href=(format!("/admin/history/{}", editing.id)) { "舊的版本" } "，" (editing.revisions) " 個" } }
                            @if editing.published && editing.drafted.is_some() { (confirm("丟掉沒發布的修改", "會回到網站上的那個版本。", "do", "discard")) }
                            @if editing.published { (confirm("下架", "網站上會看不到，內容會變成草稿。", "do", "unpublish")) }
                            (confirm("刪除", "刪掉之後 30 天內可以在「系統」找回來。", "do", "delete"))
                        }
                    }
                }
                div.stage {
                    h1.quiet { (title) }
                    p.problem role="alert" { (editing.problem) }
                    (picture_field("cover", &f.cover, Some(f.crop()), "封面"))
                    label.quiet for="title" { "標題" }
                    textarea.title #title name="title" rows="1" maxlength=(limits::TITLE) placeholder="標題" { (f.title) }
                    label.quiet for="summary" { "摘要" }
                    textarea.summary #summary name="summary" rows="1" maxlength=(limits::SUMMARY) placeholder=(if article { "摘要，會出現在列表和搜尋結果。不寫就用開頭那段。" } else { "一句話介紹這個作品" }) { (f.summary) }
                    div.source data-markdown {
                        textarea name="body" aria-label="內文" rows="24" spellcheck="false" placeholder="開始寫，或輸入 / 叫出選單" { (f.body) }
                    }
                    p.hint.meta { "用 Markdown 寫。" code { "||文字||" } " 是暴雷，圖片可以直接拖進來或貼上。" }
                }
                div.more.prose data-preview { (Raw(&rendered)) }
            }
        },
    )
}
