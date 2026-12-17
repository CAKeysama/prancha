//! Túnel local que leva o servidor das fontes do Mihon ao DNS sobre HTTPS (X02).
//!
//! O servidor das fontes é um programa Java, que resolve os nomes pelo DNS do sistema. Quando o DNS sobre HTTPS está
//! ligado, o Prancha o inicia com este túnel como proxy HTTPS (`-Dhttps.proxyHost`): o Java pede `CONNECT site:443`,
//! o nome é resolvido aqui pelo provedor escolhido (doh.rs) e os bytes cifrados passam sem ser lidos. O Prancha não
//! vê o conteúdo: a conexão TLS continua de ponta a ponta entre o servidor e o site.
//!
//! Só aceita conexões de 127.0.0.1, só o método CONNECT, só a porta 443 e só endereços públicos — as mesmas regras
//! de `net.rs`. Um programa local que use o túnel não alcança nada que já não alcançasse direto.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::doh::Doh;
use super::net::{is_public_ip, resolve_public};

const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEAD: usize = 8 * 1024;
/// Túneis abertos ao mesmo tempo. O servidor das fontes abre poucos; o limite só segura um programa que abuse.
const MAX_TUNNELS: usize = 128;

/// Endereços para um nome, já filtrados. Nos testes, troca o DNS por endereços locais.
pub type Resolver = Arc<dyn Fn(&str) -> Result<Vec<SocketAddr>, String> + Send + Sync>;

/// Liga o túnel numa porta livre de 127.0.0.1 e devolve a porta.
pub fn serve(doh: Arc<Doh>) -> io::Result<u16> {
    let resolve: Resolver = Arc::new(move |host| {
        let addrs = crate::extensions::net::runtime().block_on(resolve_public(&doh, host))?;
        Ok(addrs.into_iter().map(|a| SocketAddr::new(a.ip(), 443)).collect())
    });
    serve_with(resolve)
}

fn serve_with(resolve: Resolver) -> io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let open = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new().name("prancha-dns-proxy".into()).spawn(move || {
        for client in listener.incoming().flatten() {
            if open.load(Ordering::Relaxed) >= MAX_TUNNELS {
                let _ = reply(&client, 503, "Muitas conexões");
                continue;
            }
            open.fetch_add(1, Ordering::Relaxed);
            let (resolve, open) = (resolve.clone(), open.clone());
            let spawned = std::thread::Builder::new().name("prancha-dns-tunnel".into()).spawn(move || {
                if let Err(e) = handle(client, &resolve) {
                    log::debug!("túnel do DNS sobre HTTPS: {e}");
                }
                open.fetch_sub(1, Ordering::Relaxed);
            });
            if spawned.is_err() {
                log::warn!("túnel do DNS sobre HTTPS: não foi possível abrir uma thread");
            }
        }
    })?;
    Ok(port)
}

/// O destino de `CONNECT host:porta`, se ele obedece às regras.
#[derive(Debug, PartialEq, Eq)]
enum Target {
    Host(String),
    Ip(IpAddr),
}

#[derive(Debug, PartialEq, Eq)]
enum Refused {
    /// Outro método que não CONNECT.
    Method,
    /// Porta diferente de 443, endereço local ou pedido malformado.
    Target(&'static str),
}

fn parse_request_line(line: &str) -> Result<Target, Refused> {
    let mut parts = line.split_whitespace();
    let (Some(method), Some(authority), Some(version)) = (parts.next(), parts.next(), parts.next()) else {
        return Err(Refused::Target("pedido malformado"));
    };
    if !method.eq_ignore_ascii_case("CONNECT") {
        return Err(Refused::Method);
    }
    if !version.starts_with("HTTP/1.") || parts.next().is_some() {
        return Err(Refused::Target("pedido malformado"));
    }
    let Some((host, port)) = authority.rsplit_once(':') else { return Err(Refused::Target("sem porta")) };
    if port != "443" {
        return Err(Refused::Target("só a porta 443"));
    }
    let host = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    if host.is_empty() {
        return Err(Refused::Target("sem endereço"));
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return if is_public_ip(ip) { Ok(Target::Ip(ip)) } else { Err(Refused::Target("endereço local")) };
    }
    let valid = host.len() <= 253 && host.split('.').all(|label| !label.is_empty() && label.len() <= 63 && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
    if !valid {
        return Err(Refused::Target("nome inválido"));
    }
    Ok(Target::Host(host.to_ascii_lowercase()))
}

/// Lê o cabeçalho do pedido. Devolve a primeira linha e o que veio depois dele (o começo do TLS, se o cliente não esperou).
fn read_head(client: &mut TcpStream) -> io::Result<(String, Vec<u8>)> {
    let mut buffer = Vec::with_capacity(512);
    let mut chunk = [0u8; 1024];
    loop {
        if let Some(end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buffer[..end]).into_owned();
            let line = head.lines().next().unwrap_or_default().to_string();
            return Ok((line, buffer[end + 4..].to_vec()));
        }
        if buffer.len() > MAX_HEAD {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "cabeçalho grande demais"));
        }
        let read = client.read(&mut chunk)?;
        if read == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "conexão fechada antes do pedido"));
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
}

fn reply(mut client: &TcpStream, status: u16, reason: &str) -> io::Result<()> {
    write!(client, "HTTP/1.1 {status} {reason}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    client.flush()
}

fn handle(mut client: TcpStream, resolve: &Resolver) -> io::Result<()> {
    client.set_read_timeout(Some(HEAD_TIMEOUT))?;
    let (line, early) = read_head(&mut client)?;
    let target = match parse_request_line(&line) {
        Ok(target) => target,
        Err(Refused::Method) => return reply(&client, 405, "Method Not Allowed"),
        Err(Refused::Target(why)) => {
            log::debug!("túnel do DNS sobre HTTPS recusou {line:?}: {why}");
            return reply(&client, 403, "Forbidden");
        }
    };
    let addrs = match target {
        Target::Ip(ip) => vec![SocketAddr::new(ip, 443)],
        Target::Host(host) => match resolve(&host) {
            Ok(addrs) => addrs,
            Err(why) => {
                log::debug!("túnel do DNS sobre HTTPS: {host}: {why}");
                return reply(&client, 502, "Bad Gateway");
            }
        },
    };
    let Some(mut upstream) = addrs.iter().find_map(|addr| TcpStream::connect_timeout(addr, CONNECT_TIMEOUT).ok()) else {
        return reply(&client, 502, "Bad Gateway");
    };
    client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
    client.set_read_timeout(None)?;
    let _ = client.set_nodelay(true);
    let _ = upstream.set_nodelay(true);
    if !early.is_empty() {
        upstream.write_all(&early)?;
    }

    let (mut from_client, mut to_upstream) = (client.try_clone()?, upstream.try_clone()?);
    let forward = std::thread::Builder::new().name("prancha-dns-tunnel-up".into()).spawn(move || {
        let _ = io::copy(&mut from_client, &mut to_upstream);
        let _ = to_upstream.shutdown(Shutdown::Write);
    })?;
    let _ = io::copy(&mut upstream, &mut client);
    let _ = client.shutdown(Shutdown::Write);
    let _ = forward.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_connect_to_public_port_443_is_accepted() {
        assert_eq!(parse_request_line("CONNECT exemplo.com:443 HTTP/1.1"), Ok(Target::Host("exemplo.com".into())));
        assert_eq!(parse_request_line("CONNECT Exemplo.COM:443 HTTP/1.0"), Ok(Target::Host("exemplo.com".into())));
        assert_eq!(parse_request_line("CONNECT 1.1.1.1:443 HTTP/1.1"), Ok(Target::Ip("1.1.1.1".parse().unwrap())));
        assert_eq!(parse_request_line("CONNECT [2606:4700::1111]:443 HTTP/1.1"), Ok(Target::Ip("2606:4700::1111".parse().unwrap())));
        assert_eq!(parse_request_line("GET http://exemplo.com/ HTTP/1.1"), Err(Refused::Method));
        assert!(parse_request_line("CONNECT exemplo.com:80 HTTP/1.1").is_err());
        assert!(parse_request_line("CONNECT exemplo.com HTTP/1.1").is_err());
        assert!(parse_request_line("CONNECT 127.0.0.1:443 HTTP/1.1").is_err());
        assert!(parse_request_line("CONNECT 192.168.0.10:443 HTTP/1.1").is_err());
        assert!(parse_request_line("CONNECT [::1]:443 HTTP/1.1").is_err());
        assert!(parse_request_line("CONNECT exem plo.com:443 HTTP/1.1").is_err());
        assert!(parse_request_line("CONNECT exemplo.com:443 HTTP/1.1 extra").is_err());
        assert!(parse_request_line("CONNECT :443 HTTP/1.1").is_err());
    }

    fn ask(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    }

    #[test]
    fn refusals_are_answered_without_connecting() {
        let port = serve_with(Arc::new(|_: &str| Err("não deveria resolver".into()))).unwrap();
        assert!(ask(port, "GET http://exemplo.com/ HTTP/1.1\r\nHost: exemplo.com\r\n\r\n").starts_with("HTTP/1.1 405"));
        assert!(ask(port, "CONNECT exemplo.com:22 HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(ask(port, "CONNECT 127.0.0.1:443 HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(ask(port, "CONNECT exemplo.com:443 HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 502"));
    }

    #[test]
    fn the_tunnel_carries_bytes_both_ways_to_the_resolved_address() {
        // Um "site" local que devolve o que recebe, no lugar do endereço público que o DNS daria.
        let site = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let site_addr = site.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut conn, _) = site.accept().unwrap();
            let mut buf = [0u8; 64];
            loop {
                match conn.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => conn.write_all(&buf[..n]).unwrap(),
                }
            }
        });
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = asked.clone();
        let port = serve_with(Arc::new(move |host: &str| {
            seen.lock().unwrap().push(host.to_string());
            Ok(vec![site_addr])
        }))
        .unwrap();

        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        // O começo do TLS pode vir junto com o pedido.
        stream.write_all(b"CONNECT fonte.exemplo:443 HTTP/1.1\r\nHost: fonte.exemplo:443\r\n\r\nola").unwrap();
        let established = b"HTTP/1.1 200 Connection Established\r\n\r\n";
        let mut head = vec![0u8; established.len()];
        stream.read_exact(&mut head).unwrap();
        assert_eq!(head, established);
        let mut echoed = [0u8; 3];
        stream.read_exact(&mut echoed).unwrap();
        assert_eq!(&echoed, b"ola");
        stream.write_all(b" mundo").unwrap();
        let mut more = [0u8; 6];
        stream.read_exact(&mut more).unwrap();
        assert_eq!(&more, b" mundo");
        assert_eq!(*asked.lock().unwrap(), vec!["fonte.exemplo".to_string()]);
    }
}
