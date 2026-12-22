//! Statistics and the list of single visits.

use super::super::site::view;
use super::super::visitor::Visitor;
use crate::app::App;
use crate::db::visits;
use crate::error::Result;
use crate::pages::admin::visits::{self as pages, LOG_ROWS, PERIODS};
use axum::extract::{Query, State};
use maud::Html;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct PeriodQuery {
    days: Option<i64>,
}

pub async fn report(State(app): State<Arc<App>>, visitor: Visitor, Query(query): Query<PeriodQuery>) -> Result<Html> {
    let days = query.days.filter(|days| PERIODS.iter().any(|(length, _)| length == days)).unwrap_or(7);
    let now = crate::now();
    let (report, latest) = app.db.read(move |c| Ok((visits::report(c, now, days)?, visits::list(c, None, None, 12)?))).await?;
    Ok(pages::visits(&view(app, visitor).await?, &report, days, &latest))
}

#[derive(Deserialize)]
pub struct LogQuery {
    ip: Option<String>,
    before: Option<i64>,
}

pub async fn log(State(app): State<Arc<App>>, visitor: Visitor, Query(query): Query<LogQuery>) -> Result<Html> {
    let ip = query.ip.map(|ip| ip.trim().to_owned()).filter(|ip| !ip.is_empty());
    let wanted = ip.clone();
    let visits = app.db.read(move |c| visits::list(c, wanted.as_deref(), query.before, LOG_ROWS as i64)).await?;
    Ok(pages::log(&view(app, visitor).await?, &visits, ip.as_deref()))
}
