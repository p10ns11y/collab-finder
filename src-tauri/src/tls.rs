use std::sync::Once;

pub fn install_provider() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

pub fn client_builder() -> reqwest::ClientBuilder {
    install_provider();
    reqwest::Client::builder()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::NamedGroup;
    use std::io::Read;
    use std::net::TcpListener;
    use std::time::Duration;

    const TLS_HANDSHAKE: u8 = 22;
    const EXT_SUPPORTED_GROUPS: u16 = 10;

    fn be16(b: &[u8], at: usize) -> usize {
        usize::from(u16::from_be_bytes([b[at], b[at + 1]]))
    }

    fn offered_groups(record: &[u8]) -> Vec<u16> {
        assert_eq!(record[0], TLS_HANDSHAKE, "first record is a handshake");
        let mut at = 5 + 4 + 2 + 32;
        at += 1 + usize::from(record[at]);
        at += 2 + be16(record, at);
        at += 1 + usize::from(record[at]);
        let end = at + 2 + be16(record, at);
        at += 2;
        while at + 4 <= end {
            let (kind, len) = (be16(record, at), be16(record, at + 2));
            if kind == usize::from(EXT_SUPPORTED_GROUPS) {
                let list = &record[at + 6..at + 4 + len];
                return list
                    .chunks(2)
                    .map(|g| u16::from_be_bytes([g[0], g[1]]))
                    .collect();
            }
            at += 4 + len;
        }
        Vec::new()
    }

    fn capture_client_hello(listener: TcpListener) -> Vec<u8> {
        let (mut conn, _) = listener.accept().expect("accept");
        conn.set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = conn.read(&mut chunk).expect("read client hello");
            assert!(n > 0, "client closed before sending a hello");
            buf.extend_from_slice(&chunk[..n]);
            if buf.len() >= 5 && buf.len() >= 5 + be16(&buf, 3) {
                return buf;
            }
        }
    }

    #[test]
    fn provider_lists_x25519_mlkem768_first() {
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        assert_eq!(provider.kx_groups[0].name(), NamedGroup::X25519MLKEM768);
    }

    #[tokio::test]
    async fn reqwest_client_hello_offers_x25519_mlkem768_first() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || capture_client_hello(listener));

        let client = client_builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap();
        let _ = client
            .get(format!("https://127.0.0.1:{port}/"))
            .send()
            .await;

        let record = server.join().unwrap();
        let groups = offered_groups(&record);
        assert_eq!(
            groups.first().copied(),
            Some(u16::from(NamedGroup::X25519MLKEM768))
        );
        assert!(groups.contains(&u16::from(NamedGroup::X25519)));
    }
}
