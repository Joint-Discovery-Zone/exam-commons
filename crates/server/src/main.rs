mod snapshot;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mode = std::env::args().nth(1);
    if mode.as_deref() == Some("--openapi") {
        println!("{}", exam_commons_server::openapi_document());
        return Ok(());
    }
    if mode.as_deref() == Some("--check-mcp-schemas") {
        exam_commons_server::check_tool_schemas()?;
        return Ok(());
    }
    dotenvy::dotenv().ok();
    if mode.as_deref() == Some("--download-snapshot") {
        let source = std::env::var("REMOTE_DATABASE_URL")
            .ok()
            .filter(|url| !url.trim().is_empty())
            .ok_or("REMOTE_DATABASE_URL is required to download the development snapshot")?;
        return snapshot::download(&source).await;
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    let local_addr = listener.local_addr()?;
    println!("Exam Commons API listening on http://{local_addr}");

    axum::serve(listener, exam_commons_server::router(local_addr)).await?;
    Ok(())
}
