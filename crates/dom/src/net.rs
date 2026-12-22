//! Requests to the server.

use crate::{on, window};
use js_sys::{JSON, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{FormData, HtmlFormElement, ProgressEvent, RequestInit, Response, UrlSearchParams, XmlHttpRequest};

pub struct Reply {
    pub ok: bool,
    pub status: u16,
    /// Where the answer came from, after redirects.
    pub url: String,
    pub html: bool,
    pub text: String,
}

impl Reply {
    /// What went wrong, in words for people.
    pub fn problem(&self) -> String {
        member(&parse(&self.text), "error").as_string().unwrap_or_else(|| format!("伺服器沒有接受這個要求（{}）。", self.status))
    }
}

pub enum Body {
    None,
    Json(String),
    Form(UrlSearchParams),
    /// With files.
    Files(FormData),
}

const UNREACHABLE: &str = "連不上伺服器，請確認網路後再試一次。";

/// Asks for a whole page.
pub async fn get(url: &str) -> Result<Reply, String> {
    fetch("GET", url, "text/html", Body::None).await
}

pub async fn fetch(method: &str, url: &str, accept: &str, body: Body) -> Result<Reply, String> {
    let options = RequestInit::new();
    options.set_method(method);
    let headers = js_sys::Object::new();
    let _ = Reflect::set(&headers, &"accept".into(), &accept.into());
    match &body {
        Body::None => {}
        Body::Json(text) => {
            let _ = Reflect::set(&headers, &"content-type".into(), &"application/json".into());
            options.set_body(&text.into());
        }
        Body::Form(form) => options.set_body(form),
        Body::Files(form) => options.set_body(form),
    }
    options.set_headers(&headers);
    let failed = |_| UNREACHABLE.to_owned();
    let response: Response = JsFuture::from(window().fetch_with_str_and_init(url, &options)).await.map_err(failed)?.unchecked_into();
    let text = JsFuture::from(response.text().map_err(failed)?).await.map_err(failed)?;
    Ok(Reply {
        ok: response.ok(),
        status: response.status(),
        url: response.url(),
        html: response.headers().get("content-type").ok().flatten().is_some_and(|kind| kind.starts_with("text/html")),
        text: text.as_string().unwrap_or_default(),
    })
}

/// Sends files and says how much of them has arrived, from 0 to 1.
pub async fn send_files(url: &str, form: &FormData, mut progress: impl FnMut(f64) + 'static) -> Result<Reply, String> {
    let failed = |_| UNREACHABLE.to_owned();
    let request = XmlHttpRequest::new().map_err(failed)?;
    request.open("POST", url).map_err(failed)?;
    let _ = request.set_request_header("accept", "*/*");
    let moving = request
        .upload()
        .ok()
        .map(|upload| on(&upload, "progress", move |event: ProgressEvent| progress(event.loaded() / event.total().max(1.0))));
    let over = Promise::new(&mut |done, _| request.set_onloadend(Some(&done)));
    request.send_with_opt_form_data(Some(form)).map_err(failed)?;
    let _ = JsFuture::from(over).await;
    drop(moving);
    let status = request.status().unwrap_or_default();
    if status == 0 {
        return Err(UNREACHABLE.to_owned());
    }
    let text = request.response_text().ok().flatten().unwrap_or_default();
    Ok(Reply { ok: (200..300).contains(&status), status, url: request.response_url(), html: false, text })
}

/// Sends a form in the background, the way the browser would have. Which button was pressed is
/// not part of a form's data, so it is given separately.
pub async fn submit(form: &HtmlFormElement, pressed: Option<(&str, &str)>) -> Result<Reply, String> {
    let data = FormData::new_with_form(form).map_err(|_| "表單讀不到。".to_owned())?;
    if let Some((name, value)) = pressed {
        let _ = data.set_with_str(name, value);
    }
    let body = if form.enctype() == "multipart/form-data" {
        Body::Files(data)
    } else {
        Body::Form(UrlSearchParams::new_with_str_sequence_sequence(&js_sys::Array::from(&data)).map_err(|_| "表單讀不到。".to_owned())?)
    };
    fetch("POST", &form.action(), "*/*", body).await
}

/// `undefined` when it is not JSON.
pub fn parse(text: &str) -> JsValue {
    JSON::parse(text).unwrap_or(JsValue::UNDEFINED)
}

/// A member of an object or an item of a list; `undefined` when there is none.
pub fn member(value: &JsValue, name: &str) -> JsValue {
    if value.is_object() { Reflect::get(value, &name.into()).unwrap_or(JsValue::UNDEFINED) } else { JsValue::UNDEFINED }
}
