//! Requests that are answered before all of them has arrived, such as a large upload from someone
//! who is not signed in any more. Closing the connection at that point makes nginx report a
//! failure and drop the answer, so the rest is read first, by nobody.

use axum::Error;
use axum::body::{Body, Bytes, HttpBody};
use axum::extract::Request;
use http_body::{Frame, SizeHint};
use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(30);

struct Whole(Body);

impl HttpBody for Whole {
    type Data = Bytes;
    type Error = Error;

    fn poll_frame(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<Option<Result<Frame<Bytes>, Error>>> {
        Pin::new(&mut self.0).poll_frame(context)
    }

    fn is_end_stream(&self) -> bool {
        self.0.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.0.size_hint()
    }
}

impl Drop for Whole {
    fn drop(&mut self) {
        let mut rest = std::mem::take(&mut self.0);
        if !rest.is_end_stream() {
            tokio::spawn(tokio::time::timeout(PATIENCE, async move {
                while let Some(Ok(_)) = poll_fn(|context| Pin::new(&mut rest).poll_frame(context)).await {}
            }));
        }
    }
}

pub fn read_to_the_end(request: Request) -> Request {
    if request.body().is_end_stream() { request } else { request.map(|body| Body::new(Whole(body))) }
}

#[cfg(test)]
mod tests {
    use crate::http::router;
    use std::net::SocketAddr;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    #[tokio::test]
    async fn the_answer_arrives_although_the_request_was_not_wanted() {
        let site = crate::testing::site();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = router(site.app.clone()).into_make_service_with_connect_info::<SocketAddr>();
        let server = tokio::spawn(async move { axum::serve(listener, service).await });
        let mut stream = TcpStream::connect(address).await.unwrap();
        let body = vec![b'x'; 20 * 1024 * 1024];
        let head = format!(
            "POST /admin/upload?kind=picture HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nConnection: close\r\n\
             Content-Type: multipart/form-data; boundary=x\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        // Like nginx, this writes everything before it looks for the answer.
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(&body).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        assert!(answer.starts_with("HTTP/1.1 401") && answer.contains("請重新登入"), "{answer}");
        server.abort();
    }
}
