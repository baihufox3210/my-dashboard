//! Writing, publishing and taking back articles, projects and collections.

use super::super::form::Sent;
use super::super::site::view;
use super::super::visitor::Visitor;
use super::back;
use crate::app::App;
use crate::db::posts::{self, Draft, Fields, Kind, Post, split_tags};
use crate::db::visits::views_of_posts;
use crate::error::{Error, Result};
use crate::pages::admin::editor::{Choice, Editing, editor};
use crate::pages::admin::posts as pages;
use crate::uploads::{Expected, keep};
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use baihu_core::time::clock_label;
use maud::Html;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

pub async fn list(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    let (drafts, views) = app.db.read(|c| Ok((posts::drafts(c)?, views_of_posts(c)?))).await?;
    Ok(pages::list(&view(app, visitor).await?, &drafts, &views))
}

/// Every new post has its address from the start, so reloading the page keeps the draft.
pub async fn new(Path(kind): Path<String>) -> Result<Redirect> {
    let kind = Kind::from_key(&kind).ok_or_else(Error::not_found)?;
    Ok(Redirect::to(&format!("/admin/edit/{}?new={}", uuid::Uuid::new_v4(), kind.key())))
}

pub async fn old_address(Path(id): Path<String>) -> Redirect {
    Redirect::permanent(&format!("/admin/edit/{}", crate::pages::public::encode(&id)))
}

/// What is known about a post: the published version and the draft.
struct Known {
    post: Option<Post>,
    draft: Option<Draft>,
    revisions: usize,
}

impl Known {
    async fn read(app: &App, id: &str) -> Result<Self> {
        let id = id.to_owned();
        app.db
            .read(move |c| {
                Ok(Self { post: posts::find(c, &id)?, draft: posts::draft(c, &id)?, revisions: posts::revisions(c, &id)?.len() })
            })
            .await
    }

    /// See `Editing::version`.
    fn version(&self) -> String {
        let (draft, post) = (self.draft.as_ref().map_or(0, |d| d.saved_at), self.post.as_ref().map_or(0, |p| p.updated_at));
        format!("{draft}-{post}")
    }

    fn kind(&self) -> Option<Kind> {
        self.post.as_ref().map(|post| post.kind).or_else(|| self.draft.as_ref().map(|draft| draft.kind))
    }

    fn editing(&self, id: String, kind: Kind, fields: Fields) -> Editing {
        Editing {
            id,
            kind,
            fields,
            published: self.post.is_some(),
            drafted: self.draft.as_ref().map(|draft| draft.saved_at),
            version: self.version(),
            revisions: self.revisions,
            choices: Vec::new(),
            problem: String::new(),
            conflict: false,
        }
    }
}

#[derive(Deserialize)]
pub struct EditQuery {
    new: Option<String>,
}

pub async fn edit(State(app): State<Arc<App>>, visitor: Visitor, Path(id): Path<String>, Query(query): Query<EditQuery>) -> Result<Html> {
    let known = Known::read(&app, &id).await?;
    let fresh = query.new.as_deref().and_then(Kind::from_key).filter(|_| uuid::Uuid::parse_str(&id).is_ok());
    let kind = known.kind().or(fresh).ok_or_else(Error::not_found)?;
    let fields = known.draft.as_ref().map(|draft| &draft.fields).or(known.post.as_ref().map(|post| &post.fields)).cloned();
    let fields = fields.unwrap_or_default();
    let choices = choices(&app, kind, &fields.members).await?;
    Ok(editor(&view(app, visitor).await?, &Editing { choices, ..known.editing(id, kind, fields) }))
}

/// The articles a collection can have: first the ones in it, in their order, then the others.
async fn choices(app: &App, kind: Kind, members: &[String]) -> Result<Vec<Choice>> {
    if kind != Kind::Collection {
        return Ok(Vec::new());
    }
    let choice = |id: &str, title: &str, published| Choice {
        id: id.to_owned(),
        title: title.to_owned(),
        published,
        chosen: members.iter().any(|member| member == id),
    };
    let drafts = app.db.read(posts::drafts).await?;
    let unpublished = drafts.iter().filter(|draft| draft.kind == Kind::Article && !draft.published);
    let mut choices: Vec<Choice> = unpublished.map(|draft| choice(&draft.id, &draft.fields.title, false)).collect();
    choices.extend(app.library().articles.iter().map(|entry| choice(&entry.post.id, &entry.post.fields.title, true)));
    choices.sort_by_key(|choice| members.iter().position(|member| *member == choice.id).unwrap_or(usize::MAX));
    Ok(choices)
}

fn read_fields(sent: &Sent, kind: Kind) -> Fields {
    let number = |name: &str, other: f64| sent.get(name).and_then(|value| value.parse().ok()).unwrap_or(other);
    let gone = |name: &str| sent.get(name) == Some("1");
    let file = |name: &str| if gone(&format!("{name}_remove")) { String::new() } else { sent.text(name) };
    Fields {
        title: sent.text("title"),
        summary: sent.text("summary"),
        body: sent.text("body"),
        category: sent.text("category"),
        tags: split_tags(&sent.text("tags")),
        cover: file("cover"),
        cover_x: number("cover_x", 50.0),
        cover_y: number("cover_y", 50.0),
        cover_scale: number("cover_scale", 1.0),
        link: sent.text("link"),
        document: file("document"),
        document_name: sent.text("document_name"),
        seo_title: sent.text("seo_title"),
        seo_description: sent.text("seo_description"),
        members: if kind == Kind::Collection { sent.all("members") } else { Vec::new() },
        published_at: None,
    }
}

/// Files that came with the form, from browsers without scripts.
async fn keep_files(app: &Arc<App>, sent: &mut Sent, fields: &mut Fields) -> Result<()> {
    if let Some(file) = sent.take_file("cover_file") {
        fields.cover = format!("/uploads/{}", keep(app, Expected::Picture, &file.name, file.bytes).await?.name);
        (fields.cover_x, fields.cover_y, fields.cover_scale) = (50.0, 50.0, 1.0);
    }
    if let Some(file) = sent.take_file("document_file") {
        if fields.document_name.is_empty() {
            fields.document_name = file.name.trim_end_matches(".pdf").to_owned();
        }
        fields.document = format!("/uploads/{}", keep(app, Expected::Document, &file.name, file.bytes).await?.name);
    }
    Ok(())
}

pub async fn save(State(app): State<Arc<App>>, visitor: Visitor, Path(id): Path<String>, mut sent: Sent) -> Result<Response> {
    let known = Known::read(&app, &id).await?;
    let now = crate::now();
    let post_id = id.clone();
    match sent.get("do") {
        Some("delete") => {
            app.db.write(move |c| posts::delete(c, &post_id, now)).await?;
            app.refresh().await?;
            return Ok(back("/admin/posts", "deleted"));
        }
        Some("discard") if known.post.is_some() => {
            app.db.write(move |c| posts::delete_draft(c, &post_id)).await?;
            return Ok(back(&format!("/admin/edit/{id}"), "discarded"));
        }
        _ => {}
    }
    let named = Kind::from_key(&sent.text("kind")).filter(|_| uuid::Uuid::parse_str(&id).is_ok());
    let kind = known.kind().or(named).ok_or_else(Error::not_found)?;
    let mut fields = read_fields(&sent, kind);
    let publish = sent.get("do") == Some("publish");
    let conflict = sent.get("force") != Some("1") && sent.get("version") != Some(&known.version());
    let checked = async {
        if conflict {
            return Err(Error::new(
                StatusCode::CONFLICT,
                "這篇在別的分頁或裝置上改過了。再按一次會用這裡的內容蓋過去，重新整理則會看到那邊的。",
            ));
        }
        keep_files(&app, &mut sent, &mut fields).await?;
        fields = fields.clone().clean()?;
        if publish { fields.check_publishable(kind) } else { Ok(()) }
    }
    .await;
    if let Err(error) = checked {
        if !visitor.wants_page || error.status.is_server_error() {
            return Err(error);
        }
        let choices = choices(&app, kind, &fields.members).await?;
        let editing = Editing { choices, problem: error.message, conflict, ..known.editing(id, kind, fields) };
        return Ok((error.status, editor(&view(app, visitor).await?, &editing)).into_response());
    }
    fields.published_at = known.draft.as_ref().and_then(|draft| draft.fields.published_at);
    if publish {
        let post = app.db.write(move |c| posts::publish(c, &post_id, kind, fields, now)).await?;
        app.refresh().await?;
        let path = format!("{}/{}", kind.path(), post.id);
        return Ok(if visitor.wants_page { Redirect::to(&path).into_response() } else { Json(json!({ "url": path })).into_response() });
    }
    let unpublish = sent.get("do") == Some("unpublish") && known.post.is_some();
    let same = known.post.as_ref().is_some_and(|post| post.fields == fields) || (known.kind().is_none() && fields == Fields::default());
    app.db
        .write(move |c| {
            if same {
                posts::delete_draft(c, &post_id)?;
            } else {
                posts::save_draft(c, &post_id, kind, &fields, now)?;
            }
            if unpublish { posts::unpublish(c, &post_id, now).map(drop) } else { Ok(()) }
        })
        .await?;
    if unpublish {
        app.refresh().await?;
        return Ok(back(&format!("/admin/edit/{id}"), "unpublished"));
    }
    if visitor.wants_page {
        return Ok(back(&format!("/admin/edit/{id}?new={}", kind.key()), "saved"));
    }
    let known = Known::read(&app, &id).await?;
    Ok(Json(
        json!({ "version": known.version(), "at": clock_label(now), "draft": known.draft.is_some(), "published": known.post.is_some() }),
    )
    .into_response())
}

fn title(known: &Known) -> String {
    let fields = known.draft.as_ref().map(|draft| &draft.fields).or(known.post.as_ref().map(|post| &post.fields));
    fields.map(|fields| fields.title.clone()).unwrap_or_default()
}

pub async fn history(State(app): State<Arc<App>>, visitor: Visitor, Path(id): Path<String>) -> Result<Html> {
    let known = Known::read(&app, &id).await?;
    if known.kind().is_none() {
        return Err(Error::not_found());
    }
    let post_id = id.clone();
    let revisions = app.db.read(move |c| posts::revisions(c, &post_id)).await?;
    Ok(pages::history(&view(app, visitor).await?, &id, &title(&known), &revisions))
}

pub async fn old_version(State(app): State<Arc<App>>, visitor: Visitor, Path((id, revision)): Path<(String, i64)>) -> Result<Html> {
    let revision = app.db.read(move |c| posts::revision(c, revision)).await?;
    let revision = revision.filter(|revision| revision.post_id == id).ok_or_else(Error::not_found)?;
    Ok(pages::old_version(&view(app, visitor).await?, &revision))
}

/// Makes an earlier version the draft. The draft that was there becomes a version itself.
pub async fn revive(State(app): State<Arc<App>>, Path((id, revision)): Path<(String, i64)>) -> Result<Response> {
    let post_id = id.clone();
    let revived = app.db.write(move |c| posts::revive(c, &post_id, revision, crate::now())).await?;
    if revived { Ok(back(&format!("/admin/edit/{id}"), "revived")) } else { Err(Error::not_found()) }
}
