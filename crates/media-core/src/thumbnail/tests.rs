use std::io::{Read, Write};
use std::net::TcpListener;

use super::*;

type TestResult = Result<(), Failure>;

/// Answers one request with `body`.
fn serve(status: &str, body: Vec<u8>) -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/picture", listener.local_addr()?);
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    Ok(url)
}

#[tokio::test]
async fn a_webp_becomes_a_small_picture_of_the_same_shape() -> TestResult {
    let cover = include_bytes!("../../tests/golden/media/cover.webp");
    let original = decode_image(Cursor::new(cover))?;
    let small = load(&serve("200 OK", cover.to_vec())?, false).await?;
    assert!(small.width <= WIDTH && small.height <= HEIGHT);
    assert!(small.width == WIDTH || small.height == HEIGHT);
    assert_eq!(small.rgba.len() as u32, small.width * small.height * 4);
    let shape = |width: u32, height: u32| f64::from(width) / f64::from(height);
    let change = shape(small.width, small.height) - shape(original.width(), original.height());
    assert!(change.abs() < 0.02, "{change}");
    Ok(())
}

#[tokio::test]
async fn bad_answers_are_errors() -> TestResult {
    assert!(
        load(&serve("404 Not Found", Vec::new())?, false)
            .await
            .is_err()
    );
    assert!(
        load(&serve("200 OK", b"<html>".to_vec())?, false)
            .await
            .is_err()
    );
    let huge = vec![0; MAX_BYTES + 1];
    let error = load(&serve("200 OK", huge)?, false).await.err();
    let text = error.map(|error| error.to_string());
    assert_eq!(text.as_deref(), Some("the picture is too large"));
    Ok(())
}

#[tokio::test]
async fn plain_http_and_missing_links_show_nothing() -> TestResult {
    let url = serve("200 OK", Vec::new())?;
    assert_eq!(fetch(&url).await, None);
    assert_eq!(fetch("").await, None);
    Ok(())
}
