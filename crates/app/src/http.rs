use anyhow::{Context as _, anyhow};
use futures::future::BoxFuture;
use http_client::{AsyncBody, HttpClient, Request, Response, StatusCode};
use reqwest::Client;
use tokio::runtime::Handle;

#[derive(Clone)]
pub struct GpuiHttpClient {
    client: Client,
    handle: Handle,
}

impl GpuiHttpClient {
    pub fn new(handle: Handle) -> Result<Self, String> {
        let _guard = handle.enter();
        let client = Client::builder()
            .user_agent(concat!("soniq/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(8))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|error| format!("Не удалось создать HTTP-клиент: {error}"))?;
        Ok(Self { client, handle })
    }
}

impl HttpClient for GpuiHttpClient {
    fn user_agent(&self) -> Option<&http_client::http::HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&http_client::Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let client = self.client.clone();
        let handle = self.handle.clone();
        Box::pin(async move {
            let (sender, receiver) = futures::channel::oneshot::channel();
            handle.spawn(async move {
                let result = send_request(client, request).await;
                let _ = sender.send(result);
            });
            receiver
                .await
                .map_err(|_| anyhow!("HTTP request task was cancelled"))?
        })
    }
}

async fn send_request(
    client: Client,
    request: Request<AsyncBody>,
) -> anyhow::Result<Response<AsyncBody>> {
    let method = reqwest::Method::from_bytes(request.method().as_str().as_bytes())
        .context("invalid HTTP method")?;
    let url = reqwest::Url::parse(&request.uri().to_string()).context("invalid URL")?;
    let mut builder = client.request(method, url);
    for (name, value) in request.headers() {
        builder = builder.header(name.as_str(), value.as_bytes());
    }
    let response = builder.send().await.context("request failed")?;
    let status = StatusCode::from_u16(response.status().as_u16())?;
    let headers = response.headers().clone();
    let bytes = response.bytes().await.context("could not read response")?;
    let mut output = Response::builder().status(status);
    for (name, value) in headers.iter() {
        output = output.header(name.as_str(), value.as_bytes());
    }
    Ok(output.body(AsyncBody::from_bytes(bytes))?)
}
